mod answers;
mod company;
mod due;
mod engine;
mod format;
mod held;
mod history;
mod owner;
mod provenance;
mod refresh;
mod registration;
pub(crate) use registration::Registrations;
mod requests;
pub(crate) use requests::{Redraft, ShareOutcome, Unread};
mod restore;
#[cfg(feature = "request-retry")]
mod retry;
mod rows;
mod session;
pub(crate) use session::{Change, SESSION_LIFETIME, Session, clear_sessions};

pub(crate) use company::{CompanyStore, TokenFailure, TokenStore};
pub(crate) use format::{check_files, prepare_files};
pub(crate) use held::{HeldDecision, HeldOutcome, HeldText};
pub(crate) use history::{Event, HistoryPage};
pub(crate) use owner::{PermissionFacts, ReadRecord, Standing, StopOutcome};
pub(crate) use refresh::Attempt;

use std::sync::Arc;

use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};

use crate::{
    data_dir::DataDir,
    domain::*,
    ports::{Clock, IdSource},
};

use engine::Engine;
use history::{Subject, record};

#[derive(Debug)]
pub(crate) enum Failure {
    Denied,
    Unauthorized,
    TooManyOpenRequests,
    /// A restore lost the newest text, and the person has not chosen one yet.
    NewestLost,
    #[cfg(feature = "request-retry")]
    RetryStorageFull,
    RequestUnavailable,
    Conflict,
    Internal,
}

impl From<rusqlite::Error> for Failure {
    fn from(error: rusqlite::Error) -> Self {
        database_error(error);
        Self::Internal
    }
}

pub(crate) type Result<T> = std::result::Result<T, Failure>;

#[derive(Clone)]
pub(crate) struct Store(Arc<Engine>);

impl Store {
    pub(crate) fn open(data: DataDir, clock: Arc<dyn Clock>, ids: Arc<dyn IdSource>) -> Self {
        Self(Arc::new(Engine::new(data, clock, ids)))
    }

    pub(crate) fn company(&self) -> CompanyStore {
        CompanyStore(self.0.clone())
    }
    pub(crate) fn tokens(&self) -> TokenStore {
        TokenStore(self.0.clone())
    }

    pub(crate) fn changes(&self) -> tokio::sync::watch::Receiver<()> {
        self.0.changes()
    }

    pub(crate) async fn run_expirations(&self) -> rusqlite::Result<()> {
        self.0.run_expirations().await
    }
}

fn digest(secret: &str) -> [u8; 32] {
    Sha256::digest(secret.as_bytes()).into()
}

fn database_error(error: rusqlite::Error) {
    eprintln!("OpenAngel database operation failed: {error}");
}
