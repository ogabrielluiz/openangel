use rusqlite::Transaction;
use std::sync::MutexGuard;
use tokio::sync::watch;

use super::*;

pub(super) struct Engine {
    data: DataDir,
    clock: Arc<dyn Clock>,
    pub(super) ids: Arc<dyn IdSource>,
    changes: watch::Sender<()>,
}

impl Engine {
    pub(super) fn new(data: DataDir, clock: Arc<dyn Clock>, ids: Arc<dyn IdSource>) -> Self {
        Self {
            data,
            clock,
            ids,
            changes: watch::Sender::new(()),
        }
    }

    pub(super) fn owner_token(&self) -> &crate::data_dir::OwnerToken {
        &self.data.owner_token
    }

    pub(super) fn sign_in_code(&self) -> &crate::data_dir::SignInCode {
        &self.data.sign_in_code
    }

    pub(super) fn clock(&self) -> &dyn Clock {
        self.clock.as_ref()
    }

    fn access(&self) -> rusqlite::Result<(MutexGuard<'_, Connection>, Timestamp)> {
        let mut conn = self.data.database.lock().expect("database mutex poisoned");
        let now = Timestamp::from_timestamp_millis(self.clock.now().timestamp_millis())
            .expect("clock returned an invalid timestamp");
        #[cfg(feature = "request-retry")]
        retry::expire(&conn, now)?;
        let due = due::items(&conn, now.timestamp_millis(), -1)?;
        if !due.is_empty() {
            self.commit(&mut conn, |tx| {
                for (at, item) in due {
                    item.apply(tx, at)?;
                }
                Ok::<(), rusqlite::Error>(())
            })?;
        }
        Ok((conn, now))
    }

    pub(super) fn read<T, E>(
        &self,
        query: impl FnOnce(&Connection, Timestamp) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E>
    where
        E: From<rusqlite::Error>,
    {
        let (conn, now) = self.access()?;
        conn.pragma_update(None, "query_only", true)?;
        let result = query(&conn, now);
        conn.pragma_update(None, "query_only", false)?;
        result
    }

    pub(super) fn write<T, E>(
        &self,
        change: impl FnOnce(&Transaction<'_>, Timestamp) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E>
    where
        E: From<rusqlite::Error>,
    {
        let (mut conn, now) = self.access()?;
        self.commit(&mut conn, |tx| change(tx, now))
    }

    fn commit<T, E>(
        &self,
        conn: &mut Connection,
        change: impl FnOnce(&Transaction<'_>) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E>
    where
        E: From<rusqlite::Error>,
    {
        let tx = conn.transaction()?;
        let result = change(&tx)?;
        tx.commit()?;
        self.changes.send_replace(());
        Ok(result)
    }

    pub(super) fn changes(&self) -> watch::Receiver<()> {
        self.changes.subscribe()
    }

    pub(super) async fn run_expirations(&self) -> rusqlite::Result<()> {
        let mut changes = self.changes();
        loop {
            let next = {
                let (conn, _) = self.access()?;
                let next = due::items(&conn, i64::MAX, 1)?
                    .into_iter()
                    .next()
                    .map(|(at, _)| at);
                #[cfg(feature = "request-retry")]
                let next = next.into_iter().chain(retry::next_expiry(&conn)?).min();
                next
            };
            if let Some(at) = next {
                tokio::select! {
                    _ = changes.changed() => {}
                    () = self.clock.wait_until(at) => {}
                }
            } else {
                let _ = changes.changed().await;
            }
        }
    }
}
