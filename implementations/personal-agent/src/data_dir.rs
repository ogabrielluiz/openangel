use std::{
    fs::{self, DirBuilder, File, OpenOptions, Permissions, TryLockError},
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::Mutex,
    time::Duration,
};

use rusqlite::{Connection, ErrorCode, OpenFlags, config::DbConfig};

use crate::{
    ports::{IdSource, RandomIds},
    store,
};

pub(crate) const OWNER_TOKEN_FILE: &str = "owner-token";
pub(crate) const SIGN_IN_CODE_FILE: &str = "sign-in-code";

pub(crate) struct OwnerToken(pub(crate) String);
pub(crate) struct SignInCode(pub(crate) String);

/// The store holds the agent's data. The record holds what a restore of the store must not undo.
pub(crate) struct Files {
    pub(crate) store: Connection,
    pub(crate) record: Connection,
}

pub(crate) struct DataDir {
    pub(crate) files: Mutex<Files>,
    pub(crate) owner_token: OwnerToken,
    pub(crate) sign_in_code: SignInCode,
    _lock: File,
}

impl DataDir {
    pub(crate) fn open(
        directory: &Path,
        record: Option<&Path>,
        ids: &dyn IdSource,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let paths = Paths {
            store: directory.join("openangel.sqlite"),
            record: record.map_or_else(|| directory.join("record.sqlite"), Path::to_owned),
        };
        let lock = open_lock(directory, &paths)?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                return Err(format!("data directory {} is in use", directory.display()).into());
            }
            Err(TryLockError::Error(error)) => {
                return Err(format!(
                    "cannot lock data directory {}: {error}",
                    directory.display()
                )
                .into());
            }
        }
        paths.check()?;
        lock.set_permissions(Permissions::from_mode(0o600))?;
        let record = open_record(&paths.record)?;
        let store = open_private(&paths.store)?;
        for database in [&store, &record] {
            database.execute_batch("PRAGMA foreign_keys = ON; PRAGMA synchronous = FULL;")?;
        }
        // A change is on the disk in the record before it is in the store. macOS needs this for it.
        record.execute_batch("PRAGMA fullfsync = ON;")?;
        let mut files = Files { store, record };
        store::prepare_files(&mut files)?;
        let owner_token = secret(directory, OWNER_TOKEN_FILE, || {
            Ok(format!("oa_owner_{}", ids.opaque()))
        })?;
        let sign_in_code = secret(directory, SIGN_IN_CODE_FILE, || {
            // Commit the deletion before publishing the code so startup can retry safely.
            store::clear_sessions(&files.store).map_err(io::Error::other)?;
            Ok(format!("oa_sign_in_{}", RandomIds.opaque()))
        })?;
        if owner_token == sign_in_code {
            return Err("The owner token and sign-in code must be different.".into());
        }
        Ok(Self {
            files: Mutex::new(files),
            owner_token: OwnerToken(owner_token),
            sign_in_code: SignInCode(sign_in_code),
            _lock: lock,
        })
    }
}

struct Paths {
    store: PathBuf,
    record: PathBuf,
}

impl Paths {
    /// Reads the files that exist and changes nothing, so that a refused directory stays as it was.
    fn check(&self) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        if commit_was_cut_off(&self.store)? || commit_was_cut_off(&self.record)? {
            // The file can look damaged until SQLite has undone the commit. `prepare_files` decides.
            return Ok(());
        }
        let store = probe(&self.store)?;
        let record = probe(&self.record)?;
        store::check_files(store.as_ref(), record.as_ref())?;
        Ok(())
    }
}

fn open_lock(
    directory: &Path,
    paths: &Paths,
) -> Result<File, Box<dyn std::error::Error + Send + Sync>> {
    let path = directory.join("lock");
    match File::open(&path) {
        Ok(lock) => return Ok(lock),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }

    if let Err(probe_error) = paths.check() {
        return match File::open(&path) {
            Ok(lock) => Ok(lock),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Err(probe_error),
            Err(error) => Err(error.into()),
        };
    }
    DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(directory)?;
    match OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
    {
        Ok(lock) => Ok(lock),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(File::open(&path)?),
        Err(error) => Err(error.into()),
    }
}

/// Where the file really is, if there is one. SQLite keeps its own files next to it there.
fn existing(path: &Path) -> io::Result<Option<PathBuf>> {
    match fs::canonicalize(path) {
        Ok(path) => Ok(Some(path)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn probe(path: &Path) -> Result<Option<Connection>, Box<dyn std::error::Error + Send + Sync>> {
    let Some(path) = existing(path)? else {
        return Ok(None);
    };
    let database = if beside(&path, "-wal").try_exists()? {
        // An exclusive SQLite lock lets this probe read the WAL with an in-memory index.
        let database = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        database.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
        database.execute_batch("PRAGMA query_only = ON; PRAGMA locking_mode = EXCLUSIVE;")?;
        database
    } else {
        let mut uri = url::Url::from_file_path(path).map_err(|()| "Invalid database path.")?;
        uri.query_pairs_mut().append_pair("immutable", "1");
        Connection::open_with_flags(
            uri.as_str(),
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
        )?
    };
    Ok(Some(database))
}

/// Whether SQLite undoes a commit when it opens this database. The journal of a commit that
/// finished is gone, empty or starts with a zero.
fn commit_was_cut_off(database: &Path) -> io::Result<bool> {
    let Some(database) = existing(database)? else {
        return Ok(false);
    };
    let mut first = [0];
    match File::open(beside(&database, "-journal")) {
        Ok(mut journal) => Ok(journal.read(&mut first)? > 0 && first != [0]),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

/// A file that SQLite keeps next to the database.
fn beside(database: &Path, suffix: &str) -> PathBuf {
    let mut name = database.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

fn open_private(path: &Path) -> Result<Connection, Box<dyn std::error::Error + Send + Sync>> {
    OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)?
        .set_permissions(Permissions::from_mode(0o600))?;
    Ok(Connection::open(path)?)
}

// The lock of the data directory does not cover a record that is kept elsewhere.
fn open_record(path: &Path) -> Result<Connection, Box<dyn std::error::Error + Send + Sync>> {
    let record = open_private(path)
        .map_err(|error| format!("Cannot open the record {}: {error}", path.display()))?;
    record.busy_timeout(Duration::ZERO)?;
    record
        .execute_batch("PRAGMA locking_mode = EXCLUSIVE; BEGIN EXCLUSIVE; COMMIT;")
        .map_err(|error| match error.sqlite_error_code() {
            Some(ErrorCode::DatabaseBusy) => {
                format!("The record {} is in use.", path.display()).into()
            }
            _ => Box::<dyn std::error::Error + Send + Sync>::from(error),
        })?;
    Ok(record)
}

fn secret(
    directory: &Path,
    name: &str,
    create: impl FnOnce() -> io::Result<String>,
) -> io::Result<String> {
    let path = directory.join(name);
    match fs::set_permissions(&path, Permissions::from_mode(0o600)) {
        Ok(()) => {
            let token = fs::read_to_string(path)?.trim().to_owned();
            if token.is_empty() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("{name} is empty."),
                ));
            }
            Ok(token)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let token = create()?;
            let mut file = tempfile::NamedTempFile::new_in(directory)?;
            writeln!(file, "{token}")?;
            file.as_file().sync_all()?;
            file.persist_noclobber(path)?;
            File::open(directory)?.sync_all()?;
            Ok(token)
        }
        Err(error) => Err(error),
    }
}
