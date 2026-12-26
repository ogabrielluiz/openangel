//! The two SQLite files: which ones this program opens, and how it makes new ones.

use rusqlite::{Connection, ErrorCode, Transaction, params};

use super::rows::stored;
use crate::{
    data_dir::Files,
    ports::{IdSource, RandomIds},
};

type Refusal = Box<dyn std::error::Error + Send + Sync>;

pub(super) struct Format {
    pub(super) version: i64,
    schema: &'static str,
    /// What the person reads when a file is damaged or has another format.
    unsupported: &'static str,
}

pub(super) const STORE_VERSION: i64 = 21;

#[cfg(not(feature = "request-retry"))]
pub(super) const STORE: Format = Format {
    version: STORE_VERSION,
    schema: include_str!("schema.sql"),
    unsupported: UNSUPPORTED_STORE,
};
#[cfg(feature = "request-retry")]
pub(super) const STORE: Format = Format {
    version: STORE_VERSION * 10 + 3,
    schema: concat!(include_str!("schema.sql"), include_str!("retry.sql")),
    unsupported: UNSUPPORTED_STORE,
};

const RECORD: Format = Format {
    version: 1,
    schema: include_str!("record.sql"),
    unsupported: "The record of your decisions is damaged, or another version wrote it. Put the right one back, or name its file with --record. Without it, use a new data directory and approve new permissions.",
};

const UNSUPPORTED_STORE: &str = "Unsupported OpenAngel database format. If an earlier version made this data directory, stop each permission there first. Then use a new data directory and approve new permissions. If this version made it, the store is damaged. The README says how to move, and how to go back to a copy.";

/// What a start finds. A store without its record is refused.
#[derive(PartialEq, Eq)]
pub(crate) enum Found {
    Nothing,
    RecordAlone,
    Both,
}

/// Reads the files that exist and changes nothing.
pub(crate) fn check_files(
    store: Option<&Connection>,
    record: Option<&Connection>,
) -> Result<Found, Refusal> {
    let has_store = STORE.is_in(store)?;
    let has_record = RECORD.is_in(record)?;
    let (Some(store), Some(record)) = (store.filter(|_| has_store), record.filter(|_| has_record))
    else {
        return match (has_store, has_record) {
            (true, _) => Err("The record of your decisions is missing, so an old copy could bring back what you stopped. Put the record back, or name its file with --record. Without it, use a new data directory and approve new permissions.".into()),
            (false, true) => Ok(Found::RecordAlone),
            (false, false) => Ok(Found::Nothing),
        };
    };
    let (start, change) =
        last_change(store, "known_record").map_err(|error| STORE.refusal(error))?;
    let has_that_change: bool = record
        .query_row(
            "SELECT EXISTS (
                 SELECT 1 FROM (SELECT start, change FROM about UNION ALL SELECT * FROM earlier_starts)
                 WHERE start = ?1 AND change >= ?2) AS has_it",
            params![start, change],
            |row| stored(row, "has_it"),
        )
        .map_err(|error| RECORD.refusal(error))?;
    if !has_that_change {
        return Err("The record of your decisions lacks a change that this data has. It is an old copy, or it belongs to another data directory. Put the right one back, or name its file with --record. Without it, use a new data directory and approve new permissions.".into());
    }
    Ok(Found::Both)
}

/// Checks both files again once SQLite has undone a commit that was cut off, and makes what is missing.
pub(crate) fn prepare_files(files: &mut Files) -> Result<(), Refusal> {
    let found = check_files(Some(&files.store), Some(&files.record))?;
    let start = RandomIds.opaque();
    // The record comes first, because a store without one is refused.
    if found == Found::Nothing {
        RECORD.create(&mut files.record, |tx| {
            tx.execute(
                "INSERT INTO about (start, change, last_note) VALUES (?1, 0, 0)",
                [&start],
            )
        })?;
    } else {
        let tx = files.record.transaction()?;
        tx.execute(
            "INSERT INTO earlier_starts SELECT start, change FROM about",
            [],
        )?;
        tx.execute("UPDATE about SET start = ?1", [&start])?;
        tx.commit()?;
    }
    if found != Found::Both {
        // A new store knows no change yet, so beside an older record it has to catch up.
        STORE.create(&mut files.store, |tx| {
            tx.execute(
                "INSERT INTO known_record (start, change) VALUES (?1, 0)",
                [&start],
            )
        })?;
    }
    Ok(())
}

/// The number of the last change that a file has, after the start that made it.
pub(super) fn last_change(file: &Connection, table: &str) -> rusqlite::Result<(String, i64)> {
    file.query_row(&format!("SELECT start, change FROM {table}"), [], |row| {
        Ok((stored(row, "start")?, stored(row, "change")?))
    })
}

impl Format {
    fn is_in(&self, connection: Option<&Connection>) -> Result<bool, Refusal> {
        let Some(connection) = connection else {
            return Ok(false);
        };
        let version = connection
            .pragma_query_value(None, "user_version", |row| {
                row.get::<_, i64>("user_version")
            })
            .map_err(|error| self.refusal(error))?;
        if version > self.version {
            return Err(format!("OpenAngel database format {version} was written by a newer version. Use that version of OpenAngel to open this data directory.").into());
        }
        let actual = schema(connection).map_err(|error| self.refusal(error))?;
        if version == 0 && actual.is_empty() {
            return Ok(false);
        }
        if version == self.version {
            let expected = Connection::open_in_memory()?;
            expected.execute_batch(self.schema)?;
            if actual == schema(&expected)? {
                return Ok(true);
            }
        }
        Err(self.unsupported.into())
    }

    fn refusal(&self, error: rusqlite::Error) -> Refusal {
        if matches!(
            error.sqlite_error_code(),
            Some(ErrorCode::NotADatabase | ErrorCode::DatabaseCorrupt)
        ) {
            self.unsupported.into()
        } else {
            error.into()
        }
    }

    pub(super) fn create(
        &self,
        connection: &mut Connection,
        first_row: impl FnOnce(&Transaction<'_>) -> rusqlite::Result<usize>,
    ) -> rusqlite::Result<()> {
        let tx = connection.transaction()?;
        tx.execute_batch(self.schema)?;
        first_row(&tx)?;
        tx.pragma_update(None, "user_version", self.version)?;
        tx.commit()
    }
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
