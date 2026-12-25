mod answers;
mod company;
mod due;
mod engine;
mod held;
mod history;
mod owner;
mod provenance;
mod refresh;
mod registration;
pub(crate) use registration::Registrations;
mod requests;
#[cfg(feature = "request-retry")]
mod retry;
mod rows;
mod session;
pub(crate) use session::{Change, SESSION_LIFETIME, Session, clear_sessions};

pub(crate) use company::{CompanyStore, TokenFailure, TokenStore};
pub(crate) use held::{HeldDecision, HeldOutcome, HeldText};
pub(crate) use history::{Event, HistoryPage};
pub(crate) use owner::{PermissionFacts, ReadRecord, Standing};
pub(crate) use refresh::Attempt;

use std::sync::Arc;

use rusqlite::OptionalExtension;
use rusqlite::{Connection, params};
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

const BASE_SCHEMA_VERSION: i64 = 21;
#[cfg(not(feature = "request-retry"))]
const SCHEMA_VERSION: i64 = BASE_SCHEMA_VERSION;
#[cfg(feature = "request-retry")]
const SCHEMA_VERSION: i64 = BASE_SCHEMA_VERSION * 10 + 3;

const UNSUPPORTED_DATABASE: &str = "Unsupported OpenAngel database format. If an earlier version made this data directory, stop each permission there first. Then use a new data directory and approve new permissions. The README says how to move.";

#[cfg(not(feature = "request-retry"))]
const SCHEMA: &str = include_str!("schema.sql");
#[cfg(feature = "request-retry")]
const SCHEMA: &str = concat!(include_str!("schema.sql"), include_str!("retry.sql"));

pub(crate) enum Database {
    Empty,
    Current,
}

pub(crate) fn check_database(
    connection: &Connection,
) -> std::result::Result<Database, Box<dyn std::error::Error + Send + Sync>> {
    let version = connection
        .pragma_query_value(None, "user_version", |row| {
            row.get::<_, i64>("user_version")
        })
        .map_err(schema_error)?;
    if version > SCHEMA_VERSION {
        return Err(format!("OpenAngel database format {version} was written by a newer version. Use that version of OpenAngel to open this data directory.").into());
    }
    let actual = schema(connection).map_err(schema_error)?;
    if version == 0 && actual.is_empty() {
        return Ok(Database::Empty);
    }
    if version == SCHEMA_VERSION {
        let expected = Connection::open_in_memory()?;
        expected.execute_batch(SCHEMA)?;
        if actual == schema(&expected)? {
            return Ok(Database::Current);
        }
    }
    Err(UNSUPPORTED_DATABASE.into())
}

fn schema(connection: &Connection) -> rusqlite::Result<Vec<(String, String, Option<String>)>> {
    connection
        .prepare(
            "SELECT type, name, sql FROM sqlite_schema
             WHERE name NOT LIKE 'sqlite\\_%' ESCAPE '\\' ORDER BY type, name",
        )?
        .query_map([], |row| {
            Ok((row.get("type")?, row.get("name")?, row.get("sql")?))
        })?
        .collect()
}

fn schema_error(error: rusqlite::Error) -> Box<dyn std::error::Error + Send + Sync> {
    if matches!(
        error.sqlite_error_code(),
        Some(rusqlite::ErrorCode::NotADatabase | rusqlite::ErrorCode::DatabaseCorrupt)
    ) {
        UNSUPPORTED_DATABASE.into()
    } else {
        error.into()
    }
}

pub(crate) fn initialize(connection: &mut Connection, database: Database) -> rusqlite::Result<()> {
    connection.execute_batch("PRAGMA foreign_keys = ON; PRAGMA synchronous = FULL;")?;
    if matches!(database, Database::Current) {
        return Ok(());
    }
    let tx = connection.transaction()?;
    tx.execute_batch(SCHEMA)?;
    tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    tx.commit()
}

fn digest(secret: &str) -> [u8; 32] {
    Sha256::digest(secret.as_bytes()).into()
}

fn database_error(error: rusqlite::Error) {
    eprintln!("OpenAngel database operation failed: {error}");
}
