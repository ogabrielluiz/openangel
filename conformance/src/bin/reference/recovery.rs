use std::{
    ffi::OsString,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use openangel_conformance::{Result, identifier};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::held::{Expiry, Held, Permission, Saved};

#[cfg(test)]
mod tests;

const RECOVERY_ERROR: &str = "cannot recover recipient state; check OA_STATE_PATH and OA_FACTS_PATH for a trusted pair or use a fresh pair";
pub const SAVE_ERROR: &str =
    "cannot persist recipient state; restart with a trusted pair or use a fresh pair";
const RANDOM_LEN: usize = 12;
const LEGACY_RANDOM_LEN: usize = 6;

type Hash = [u8; 32];

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Facts {
    format: u8,
    registration: Hash,
    id: String,
    received: u64,
    held: HeldFacts,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum HeldFacts {
    Active { digest: Hash },
    Reading,
    Expired(Expiry),
    Cleared,
    Revoked,
    None,
}

fn hash(bytes: &[u8]) -> Hash {
    Sha256::digest(bytes).into()
}

impl HeldFacts {
    fn from_held(held: &Held, payload: &[u8]) -> Self {
        match held {
            Held::Active(_) => Self::Active {
                digest: hash(payload),
            },
            Held::Expired(expiry) => Self::Expired(*expiry),
            Held::Cleared => Self::Cleared,
            Held::Revoked => Self::Revoked,
            Held::None => Self::None,
        }
    }
}

struct DiskFile {
    path: PathBuf,
    temporary_prefix: String,
}

impl DiskFile {
    fn new(path: &Path) -> Result<Self> {
        let name = path.file_name().ok_or(RECOVERY_ERROR)?;
        let parent = path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        fs::create_dir_all(parent)?;
        let path = fs::canonicalize(parent)?.join(name);
        let digest = URL_SAFE_NO_PAD.encode(hash(name.as_encoded_bytes()));
        Ok(Self {
            path,
            temporary_prefix: format!(".oa-state-{digest}-"),
        })
    }

    fn directory(&self) -> &Path {
        self.path
            .parent()
            .expect("a canonical file path has a parent")
    }

    fn metadata(&self) -> Result<Option<fs::Metadata>> {
        file_metadata(&self.path)
    }

    fn write(&self, payload: &[u8]) -> Result<()> {
        self.metadata()?;
        let mut file = tempfile::Builder::new()
            .prefix(&self.temporary_prefix)
            .rand_bytes(RANDOM_LEN)
            .suffix(".tmp")
            .tempfile_in(self.directory())?;
        let temporary = file.path().to_owned();
        let result = (|| {
            file.write_all(payload)?;
            file.as_file().sync_all()?;
            file.persist(&self.path)?;
            sync_directory(&self.path)
        })();
        if result.is_err() {
            let _ = discard_text(&temporary);
        }
        result
    }

    fn owns_temporary(&self, path: &Path) -> bool {
        path.parent() == Some(self.directory())
            && path
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(|name| {
                    name.strip_prefix(&self.temporary_prefix)?
                        .strip_suffix(".tmp")
                })
                .is_some_and(|random| random_suffix(random, RANDOM_LEN))
    }

    fn entries(&self) -> Result<Vec<PathBuf>> {
        fs::read_dir(self.directory())?
            .map(|entry| Ok(entry?.path()))
            .collect()
    }
}

fn random_suffix(suffix: &str, length: usize) -> bool {
    suffix.len() == length && suffix.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn legacy_temporary(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .and_then(|name| name.strip_prefix(".oa-state-"))
        .is_some_and(|suffix| random_suffix(suffix, LEGACY_RANDOM_LEN))
}

fn file_metadata(path: &Path) -> Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if owned_file(&metadata) => Ok(Some(metadata)),
        Ok(_) => Err(RECOVERY_ERROR.into()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn sync_directory(path: &Path) -> Result<()> {
    let directory = path.parent().expect("a canonical file path has a parent");
    Ok(fs::File::open(directory)?.sync_all()?)
}

fn overwrite(path: &Path, payload: &[u8]) -> Result<()> {
    if file_metadata(path)?.is_some() {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(path)?;
        file.write_all(payload)?;
        file.sync_all()?;
    }
    Ok(())
}

fn discard_text(path: &Path) -> Result<()> {
    if file_metadata(path)?.is_none() {
        return Ok(());
    }
    match fs::remove_file(path) {
        Ok(()) => sync_directory(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => overwrite(path, b""),
    }
}

fn owned_file(metadata: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if metadata.nlink() != 1 {
            return false;
        }
    }
    metadata.is_file()
}

fn same_file(state: &Option<fs::Metadata>, facts: &Option<fs::Metadata>) -> bool {
    #[cfg(unix)]
    if let (Some(state), Some(facts)) = (state, facts) {
        use std::os::unix::fs::MetadataExt;
        return state.dev() == facts.dev() && state.ino() == facts.ino();
    }
    false
}

pub struct RecoveryStore {
    state: DiskFile,
    facts: DiskFile,
    registration: Hash,
}

impl RecoveryStore {
    pub fn open(state: &Path, facts: Option<OsString>, registration: [&str; 5]) -> Result<Self> {
        let facts = facts.filter(|path| !path.is_empty()).unwrap_or_else(|| {
            let mut path = state.as_os_str().to_owned();
            path.push(".facts");
            path
        });
        let state = DiskFile::new(state).map_err(|_| RECOVERY_ERROR)?;
        let facts = DiskFile::new(Path::new(&facts)).map_err(|_| RECOVERY_ERROR)?;
        let state_name = state.path.to_string_lossy().to_lowercase();
        let facts_name = facts.path.to_string_lossy().to_lowercase();
        if Path::new(&state_name).starts_with(&facts_name)
            || Path::new(&facts_name).starts_with(&state_name)
            || state.owns_temporary(&facts.path)
            || facts.owns_temporary(&state.path)
            || legacy_temporary(&state.path)
            || (state.directory() == facts.directory() && legacy_temporary(&facts.path))
        {
            return Err(RECOVERY_ERROR.into());
        }
        Ok(Self {
            state,
            facts,
            registration: hash(&serde_json::to_vec(&registration)?),
        })
    }

    pub fn load(&self, now: Option<DateTime<Utc>>) -> Result<Saved> {
        self.recover(now).map_err(|_| RECOVERY_ERROR.into())
    }

    fn recover(&self, now: Option<DateTime<Utc>>) -> Result<Saved> {
        let state = self.state.metadata()?;
        let facts = self.facts.metadata()?;
        if same_file(&state, &facts) || (state.is_some() && facts.is_none()) {
            return Err(RECOVERY_ERROR.into());
        }
        let current = if facts.is_some() {
            let facts: Facts = serde_json::from_slice(&fs::read(&self.facts.path)?)?;
            if facts.format != 1
                || facts.registration != self.registration
                || !identifier(&facts.id)
            {
                return Err(RECOVERY_ERROR.into());
            }
            Some(facts)
        } else {
            None
        };
        let state_entries = self.state.entries();
        let facts_entries = self.facts.entries();
        let state_paths = state_entries.as_deref().unwrap_or_default();
        let facts_paths = facts_entries.as_deref().unwrap_or_default();
        let temporaries = state_paths
            .iter()
            .filter(|path| self.state.owns_temporary(path))
            .chain(
                facts_paths
                    .iter()
                    .filter(|path| self.facts.owns_temporary(path)),
            );
        let result = if let Some(current) = current {
            let discard_temporary = |path: &Path| -> Result<()> {
                let entry = file_metadata(path)?;
                if same_file(&state, &entry) || same_file(&facts, &entry) {
                    return Err(RECOVERY_ERROR.into());
                }
                discard_text(path)
            };
            let mut cleanup = Ok(());
            for path in temporaries {
                if let Err(error) = discard_temporary(path) {
                    cleanup = Err(error);
                }
            }
            let restored = self.recover_state(current, state.is_some(), now)?;
            cleanup?;
            Ok(restored)
        } else if temporaries.count() == 0 {
            Ok(Saved::default())
        } else {
            Err(RECOVERY_ERROR.into())
        };
        if state_paths.iter().any(|path| legacy_temporary(path)) {
            return Err(RECOVERY_ERROR.into());
        }
        state_entries?;
        facts_entries?;
        result
    }

    fn recover_state(
        &self,
        Facts {
            id, received, held, ..
        }: Facts,
        has_state: bool,
        now: Option<DateTime<Utc>>,
    ) -> Result<Saved> {
        let read_payload = || has_state.then(|| fs::read(&self.state.path).ok()).flatten();
        let held = match held {
            HeldFacts::Reading => {
                self.write_state(None, None)?;
                return Ok(Saved::default());
            }
            HeldFacts::Active { digest } => {
                if let Some(payload) = read_payload()
                    && hash(&payload) == digest
                    && let Ok(saved) = Saved::decode(&payload)
                    && let Some(permission) = &saved.0
                    && permission.id == id
                    && permission.received == received
                    && matches!(&permission.held, Held::Active(answer) if now.is_none_or(|now| answer.use_by > now))
                {
                    return Ok(saved);
                }
                let fallback = Permission {
                    id,
                    received,
                    held: Held::Expired(Expiry::Clock),
                };
                self.save(&fallback)?;
                return Ok(Saved(Some(fallback)));
            }
            HeldFacts::Expired(expiry) => Held::Expired(expiry),
            HeldFacts::Cleared => Held::Cleared,
            HeldFacts::Revoked => Held::Revoked,
            HeldFacts::None => Held::None,
        };
        let permission = Permission { id, received, held };
        let expected = permission.encode()?;
        if read_payload().as_deref() != Some(&expected) {
            self.write_state(Some(&expected), None)?;
        }
        Ok(Saved(Some(permission)))
    }

    fn mark_read_unresolved(&self, mut facts: Facts) {
        facts.held = HeldFacts::Reading;
        let _ = serde_json::to_vec(&facts)
            .map_err(Into::into)
            .and_then(|payload| overwrite(&self.facts.path, &payload))
            .or_else(|_| discard_text(&self.facts.path));
    }

    fn write_facts(&self, permission: &Permission, held: HeldFacts) -> Result<()> {
        let facts = Facts {
            format: 1,
            registration: self.registration,
            id: permission.id.clone(),
            received: permission.received,
            held,
        };
        let record = serde_json::to_vec(&facts)?;
        if self.facts.write(&record).is_err() {
            if matches!(facts.held, HeldFacts::Expired(Expiry::Clock)) {
                let _ = overwrite(&self.facts.path, &record);
            } else {
                self.mark_read_unresolved(facts);
            }
            let _ = discard_text(&self.state.path);
            return Err(SAVE_ERROR.into());
        }
        Ok(())
    }

    pub fn begin_read(&self, permission: &Permission) -> Result<()> {
        self.write_facts(permission, HeldFacts::Reading)
    }

    pub fn redact_during_read(&self, permission: &Permission) -> Result<()> {
        self.write_state(Some(&permission.encode()?), None)
    }

    pub fn save(&self, permission: &Permission) -> Result<()> {
        let payload = permission.encode()?;
        self.write_facts(permission, HeldFacts::from_held(&permission.held, &payload))?;
        if same_file(
            &self.state.metadata().ok().flatten(),
            &self.facts.metadata().ok().flatten(),
        ) {
            return Err(SAVE_ERROR.into());
        }
        let active = matches!(permission.held, Held::Active(_)).then_some(permission);
        self.write_state(Some(&payload), active)
    }

    fn write_state(&self, payload: Option<&[u8]>, active: Option<&Permission>) -> Result<()> {
        let result = match payload {
            Some(payload) => self.state.write(payload),
            None => discard_text(&self.state.path),
        };
        if result.is_err() {
            if let Some(permission) = active {
                let _ = self.write_facts(permission, HeldFacts::Expired(Expiry::Clock));
            }
            let _ = discard_text(&self.state.path);
            return Err(SAVE_ERROR.into());
        }
        Ok(())
    }
}
