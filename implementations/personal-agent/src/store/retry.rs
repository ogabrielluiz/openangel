use super::{rows::Millis, *};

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

pub(super) fn next_expiry(conn: &Connection) -> rusqlite::Result<Option<Timestamp>> {
    conn.query_row("SELECT MIN(expires_at) FROM trial_replies", [], |row| {
        Ok(row.get::<_, Option<Millis>>(0)?.map(|m| m.0))
    })
}

pub(super) fn expire(conn: &Connection, now: Timestamp) -> rusqlite::Result<()> {
    if next_expiry(conn)?.is_some_and(|at| at <= now) {
        conn.execute(
            "DELETE FROM trial_replies WHERE expires_at <= ?1",
            [Millis(now)],
        )?;
    }
    Ok(())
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
        self.0.write(|tx, now| {
            let Some(expires) = expiry(key, now) else {
                return Ok(None);
            };
            let retired: Millis =
                tx.query_row("SELECT retired_through FROM trial_clock", [], |row| {
                    row.get(0)
                })?;
            if expires <= retired.0 {
                return Ok(None);
            }
            let key_hash = digest(key);
            let fields =
                serde_json::to_vec(&(&client, key, &details)).map_err(|_| Failure::Internal)?;
            let terms_hash: [u8; 32] = Sha256::digest(fields).into();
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
