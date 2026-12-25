use rusqlite::{Transaction, TransactionBehavior};
use std::{ops::Deref, sync::MutexGuard};
use tokio::sync::watch;

use super::{restore::Record, *};
use crate::data_dir::Files;

pub(super) struct Engine {
    data: DataDir,
    pub(super) schedule: due::Schedule,
    clock: Arc<dyn Clock>,
    pub(super) ids: Arc<dyn IdSource>,
    changes: watch::Sender<()>,
}

/// One change to both files. Whatever is not asked of the record goes to the store.
pub(super) struct Writing<'a> {
    store: Transaction<'a>,
    pub(super) record: Record<'a>,
    pub(super) ids: &'a dyn IdSource,
}

impl<'a> Deref for Writing<'a> {
    type Target = Transaction<'a>;

    fn deref(&self) -> &Self::Target {
        &self.store
    }
}

impl Engine {
    pub(super) fn new(data: DataDir, clock: Arc<dyn Clock>, ids: Arc<dyn IdSource>) -> Self {
        Self {
            data,
            schedule: due::Schedule::default(),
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

    pub(super) fn access(&self) -> rusqlite::Result<(MutexGuard<'_, Files>, Timestamp)> {
        let mut files = self.data.files.lock().expect("database mutex poisoned");
        let now = Timestamp::from_timestamp_millis(self.clock.now().timestamp_millis())
            .expect("clock returned an invalid timestamp");
        if restore::behind(&files)? {
            self.commit(&mut files, |tx| restore::catch_up(tx, now))?;
        }
        let due = due::items(&files.store, now.timestamp_millis(), -1)?;
        if !due.is_empty() {
            self.commit(&mut files, |tx| {
                for (at, item) in due {
                    item.apply(tx, at)?;
                }
                Ok::<(), rusqlite::Error>(())
            })?;
        }
        Ok((files, now))
    }

    pub(super) fn read<T, E>(
        &self,
        query: impl FnOnce(&Connection, Timestamp) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E>
    where
        E: From<rusqlite::Error>,
    {
        let (files, now) = self.access()?;
        let store = &files.store;
        store.pragma_update(None, "query_only", true)?;
        let result = query(store, now);
        store.pragma_update(None, "query_only", false)?;
        result
    }

    pub(super) fn write<T, E>(
        &self,
        change: impl FnOnce(&Writing<'_>, Timestamp) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E>
    where
        E: From<rusqlite::Error>,
    {
        let (mut files, now) = self.access()?;
        self.commit(&mut files, |tx| change(tx, now))
    }

    pub(super) fn commit<T, E>(
        &self,
        files: &mut Files,
        change: impl FnOnce(&Writing<'_>) -> std::result::Result<T, E>,
    ) -> std::result::Result<T, E>
    where
        E: From<rusqlite::Error>,
    {
        let tx = Writing {
            // With this lock from the start, a program that reads the store cannot make its commit
            // fail once the record has the change.
            store: files
                .store
                .transaction_with_behavior(TransactionBehavior::Exclusive)?,
            record: Record::begin(&mut files.record)?,
            ids: self.ids.as_ref(),
        };
        let result = change(&tx)?;
        let Writing { store, record, .. } = tx;
        record.commit(&store)?;
        // If this one fails, the store is behind the record and catches up before the next read.
        store.commit()?;
        self.notify_change();
        Ok(result)
    }

    pub(super) fn notify_change(&self) {
        self.changes.send_replace(());
    }

    pub(super) fn changes(&self) -> watch::Receiver<()> {
        self.changes.subscribe()
    }

    pub(super) async fn run_expirations(&self) -> rusqlite::Result<()> {
        let mut changes = self.changes();
        loop {
            let wake = {
                let (files, now) = self.access()?;
                self.schedule.advance(&files.store, now)?
            };
            tokio::select! {
                _ = changes.changed() => {}
                () = wake.wait(self.clock.as_ref()) => {}
            }
        }
    }
}
