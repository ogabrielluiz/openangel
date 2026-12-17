use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use super::{rows::Millis, *};

#[cfg(test)]
mod tests;

fn fingerprint(client: &ClientId, key: &str, details: &RequestDetails) -> Result<[u8; 32]> {
    let fields = serde_json::to_vec(&(client, key, details)).map_err(|_| Failure::Internal)?;
    Ok(Sha256::digest(fields).into())
}

fn expiry(key: &str, now: Timestamp) -> Option<Timestamp> {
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
    let until = Timestamp::from_timestamp(seconds.parse().ok()?, 0)?;
    (now < until && until <= now + chrono::TimeDelta::seconds(60)).then_some(until)
}

fn next_expiry(conn: &Connection) -> rusqlite::Result<Option<Timestamp>> {
    conn.query_row("SELECT MIN(expires_at) FROM trial_replies", [], |row| {
        Ok(row.get::<_, Option<Millis>>(0)?.map(|m| m.0))
    })
}

#[derive(Default)]
pub(super) struct Retirement {
    pending_through: AtomicI64,
}

impl Retirement {
    pub(super) fn sweep(
        &self,
        conn: &Connection,
        now: Timestamp,
    ) -> rusqlite::Result<Option<Timestamp>> {
        let next = next_expiry(conn)?;
        let through = now
            .timestamp_millis()
            .max(self.pending_through.load(Ordering::Relaxed));
        if next.is_none_or(|at| at.timestamp_millis() > through) {
            return Ok(next);
        }

        // SQLite can block at commit. Keep the observed cutoff across clock setbacks until
        // the delete and its retirement trigger commit together.
        self.pending_through.store(through, Ordering::Relaxed);
        let timeout: u32 = conn.pragma_query_value(None, "busy_timeout", |row| row.get(0))?;
        conn.busy_timeout(Duration::ZERO)?;
        let removed = conn.execute(
            "DELETE FROM trial_replies WHERE expires_at <= ?1",
            [through],
        );
        conn.busy_timeout(Duration::from_millis(timeout.into()))?;
        removed?;
        self.pending_through.store(0, Ordering::Relaxed);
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
        let (mut conn, now) = self.0.access()?;
        let retirement = &self.0.schedule.replies;
        let Some(expires) = expiry(key, now) else {
            if let Err(error) = retirement.sweep(&conn, now)
                && !due::busy(&error)
            {
                return Err(error.into());
            }
            return Ok(None);
        };
        if retirement.pending(expires) {
            return Ok(None);
        }
        self.0.commit(&mut conn, |tx| {
            let retired: Millis =
                tx.query_row("SELECT retired_through FROM trial_clock", [], |row| {
                    row.get(0)
                })?;
            if expires <= retired.0 {
                return Ok(None);
            }
            let key_hash = digest(key);
            let terms_hash = fingerprint(&client, key, &details)?;
            let saved = tx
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
            if let Some((known, id, deadline)) = saved {
                return Ok((known == terms_hash).then_some((id, deadline)));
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
