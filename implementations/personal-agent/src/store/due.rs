use rusqlite::{
    Transaction,
    types::{FromSqlError, Type},
};

use super::{
    requests::{end_request, load_request},
    rows::{Millis, load_permission, stored},
    *,
};

pub(super) enum DueItem {
    OpenRequest(RequestId),
    UnreadPermission(PermissionId),
    ShareOnce(PermissionId),
}

#[derive(Default)]
pub(super) struct Schedule {
    #[cfg(feature = "request-retry")]
    pub(super) replies: retry::Retirement,
}

pub(super) enum Wake {
    At(Timestamp),
    OnChange,
    #[cfg(feature = "request-retry")]
    Retry(Option<Timestamp>),
}

impl Wake {
    pub(super) async fn wait(self, clock: &dyn Clock) {
        match self {
            Self::At(at) => clock.wait_until(at).await,
            Self::OnChange => std::future::pending().await,
            #[cfg(feature = "request-retry")]
            Self::Retry(ordinary) => {
                let delay = std::time::Duration::from_millis(250);
                if let Some(at) = ordinary {
                    let _ = tokio::time::timeout(delay, clock.wait_until(at)).await;
                } else {
                    tokio::time::sleep(delay).await;
                }
            }
        }
    }
}

impl Schedule {
    pub(super) fn advance(&self, conn: &Connection, _now: Timestamp) -> rusqlite::Result<Wake> {
        let next = items(conn, i64::MAX, 1)?
            .into_iter()
            .next()
            .map(|(at, _)| at);
        #[cfg(feature = "request-retry")]
        let next = match self.replies.maintain(conn, _now) {
            retry::Cleanup::Done(expiry) => next.into_iter().chain(expiry).min(),
            retry::Cleanup::Deferred => return Ok(Wake::Retry(next)),
        };
        Ok(next.map_or(Wake::OnChange, Wake::At))
    }
}

pub(super) fn items(
    conn: &Connection,
    through_millis: i64,
    limit: i64,
) -> rusqlite::Result<Vec<(Timestamp, DueItem)>> {
    conn.prepare(
        "SELECT r.decide_by AS due, 0 AS kind, r.id, r.rowid AS sequence
         FROM requests r JOIN open_requests o ON o.id = r.id
         WHERE r.decide_by <= ?1
         UNION ALL
         SELECT r.decide_by, 1, p.id, r.rowid
         FROM permissions p JOIN requests r ON r.id = p.request_id
         WHERE p.connection IS NULL AND r.decide_by <= ?1
         UNION ALL
         SELECT p.ask_by, 2, p.id, p.rowid
         FROM permissions p
         WHERE p.ask_by <= ?1 AND p.revoked_at IS NULL AND p.expiry_recorded IS NULL
         ORDER BY due, kind, sequence LIMIT ?2",
    )?
    .query_map(params![through_millis, limit], |row| {
        let item = match stored::<i64>(row, "kind")? {
            0 => DueItem::OpenRequest(stored(row, "id")?),
            1 => DueItem::UnreadPermission(stored(row, "id")?),
            2 => DueItem::ShareOnce(stored(row, "id")?),
            _ => {
                return Err(rusqlite::Error::FromSqlConversionFailure(
                    row.as_ref().column_index("kind")?,
                    Type::Integer,
                    FromSqlError::Other("invalid due kind".into()).into(),
                ));
            }
        };
        Ok((stored::<Millis>(row, "due")?.0, item))
    })?
    .collect()
}

impl DueItem {
    pub(super) fn apply(self, tx: &Transaction<'_>, at: Timestamp) -> rusqlite::Result<()> {
        match self {
            Self::OpenRequest(id) => {
                let request = load_request(tx, &id)?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
                end_request(tx, request.subject(None), at, Event::RequestExpired)
            }
            Self::UnreadPermission(id) => {
                let permission =
                    load_permission(tx, &id)?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
                tx.execute("DELETE FROM permissions WHERE id = ?1", [&id])?;
                end_request(tx, (&permission).into(), at, Event::UnreadRemoved)
            }
            Self::ShareOnce(id) => {
                let changed = tx.execute(
                    "UPDATE permissions SET expiry_recorded = ?1 WHERE id = ?2",
                    params![Millis(at), id],
                )?;
                if changed == 0 {
                    return Ok(());
                }
                let permission =
                    load_permission(tx, &id)?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
                held::discard(tx, &permission, at)?;
                record(tx, (&permission).into(), at, &Event::Expired)
            }
        }
    }
}
