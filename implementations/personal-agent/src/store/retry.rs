use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::time::Duration;

use super::{rows::Millis, *};

#[cfg(test)]
mod tests;

const MAX_REPLIES_PER_COMPANY: i64 = 10;

fn fingerprint(client: &ClientId, key: &str, details: &RequestDetails) -> Result<[u8; 32]> {
    let fields = serde_json::to_vec(&(client, key, details)).map_err(|_| Failure::Internal)?;
    Ok(Sha256::digest(fields).into())
}

fn deadline(key: &str) -> Option<Timestamp> {
    let (seconds, nonce) = key.split_once('.')?;
    if seconds.len() != 10
        || !seconds.bytes().all(|c| c.is_ascii_digit())
        || nonce.len() != 32
        || !nonce
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    {
        return None;
    }
    Timestamp::from_timestamp(seconds.parse().ok()?, 0)
}

fn next_expiry(conn: &Connection) -> rusqlite::Result<Option<Timestamp>> {
    conn.query_row("SELECT MIN(expires_at) FROM trial_replies", [], |row| {
        Ok(row.get::<_, Option<Millis>>(0)?.map(|m| m.0))
    })
}

pub(super) enum Cleanup {
    Done(Option<Timestamp>),
    Deferred,
}

#[derive(Default)]
pub(super) struct Retirement {
    pending_through: AtomicI64,
    reported: AtomicBool,
}

impl Retirement {
    pub(super) fn maintain(&self, conn: &Connection, now: Timestamp) -> Cleanup {
        match self.sweep(conn, now) {
            Ok(next) => {
                self.pending_through.store(0, Ordering::Relaxed);
                self.reported.store(false, Ordering::Relaxed);
                Cleanup::Done(next)
            }
            Err(error) => {
                self.pending_through
                    .fetch_max(now.timestamp_millis(), Ordering::Relaxed);
                let locked = matches!(
                    error.sqlite_error_code(),
                    Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked)
                );
                if !locked && !self.reported.swap(true, Ordering::Relaxed) {
                    eprintln!("OpenAngel retry reply cleanup failed. Retrying in the background.");
                }
                Cleanup::Deferred
            }
        }
    }

    fn sweep(&self, conn: &Connection, now: Timestamp) -> rusqlite::Result<Option<Timestamp>> {
        let next = next_expiry(conn)?;
        let through = now
            .timestamp_millis()
            .max(self.pending_through.load(Ordering::Relaxed));
        if next.is_none_or(|at| at.timestamp_millis() > through) {
            return Ok(next);
        }

        let timeout: u32 = conn.pragma_query_value(None, "busy_timeout", |row| row.get(0))?;
        conn.busy_timeout(Duration::ZERO)?;
        let removed = conn.execute(
            "DELETE FROM trial_replies WHERE expires_at <= ?1",
            [through],
        );
        conn.busy_timeout(Duration::from_millis(timeout.into()))?;
        removed?;
        next_expiry(conn)
    }

    fn pending(&self, expiry: Timestamp) -> bool {
        expiry.timestamp_millis() <= self.pending_through.load(Ordering::Relaxed)
    }
}

impl TokenStore {
    pub(crate) fn retry_prefix(&self) -> String {
        (self.0.clock().now() + chrono::TimeDelta::seconds(30))
            .timestamp()
            .to_string()
    }
}

impl CompanyStore {
    pub(crate) fn keyed_request(
        &self,
        client: ClientId,
        key: &str,
        details: RequestDetails,
    ) -> Result<Option<(RequestId, Timestamp)>> {
        let Some(expires) = deadline(key) else {
            return Ok(None);
        };
        let (mut files, now) = self.0.access()?;
        let store = &files.store;
        if expires > now + chrono::TimeDelta::seconds(60) {
            return Ok(None);
        }
        let retirement = &self.0.schedule.replies;
        if retirement.pending(expires) {
            return Ok(None);
        }
        let retired: Millis =
            store.query_row("SELECT retired_through FROM trial_clock", [], |row| {
                row.get(0)
            })?;
        if expires <= retired.0 {
            return Ok(None);
        }

        let key_hash = digest(key);
        let saved = store
            .query_row(
                "SELECT terms_hash, request_id, decide_by FROM trial_replies
                 WHERE client_id = ?1 AND key_hash = ?2",
                params![&client, key_hash],
                |row| {
                    let hash: [u8; 32] = row.get(0)?;
                    let deadline: Millis = row.get(2)?;
                    Ok((hash, row.get(1)?, deadline.0))
                },
            )
            .optional()?;
        if expires <= now {
            if saved.is_some() && matches!(retirement.maintain(store, now), Cleanup::Deferred) {
                self.0.notify_change();
            }
            return Ok(None);
        }
        let terms_hash = fingerprint(&client, key, &details)?;
        if let Some((known, id, deadline)) = saved {
            return Ok((known == terms_hash).then_some((id, deadline)));
        }
        self.0.commit(&mut files, |tx| {
            let retained: i64 = tx.query_row(
                "SELECT COUNT(*) FROM trial_replies WHERE client_id = ?1",
                [&client],
                |row| row.get(0),
            )?;
            if retained >= MAX_REPLIES_PER_COMPANY {
                return Err(Failure::RetryStorageFull);
            }
            let request = self.new_request(tx, now, &client, details)?;
            tx.execute(
                "INSERT INTO trial_replies
                 (client_id, key_hash, terms_hash, request_id, decide_by, expires_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    client,
                    key_hash,
                    terms_hash,
                    request.id,
                    Millis(request.decide_by),
                    Millis(expires),
                ],
            )?;
            Ok(Some((request.id, request.decide_by)))
        })
    }
}
