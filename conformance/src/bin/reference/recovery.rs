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
        match fs::symlink_metadata(&self.path) {
            Ok(metadata) if owned_file(&metadata) => Ok(Some(metadata)),
            Ok(_) => Err(RECOVERY_ERROR.into()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error.into()),
        }
    }

    fn write(&self, payload: &[u8]) -> Result<()> {
        let mut file = tempfile::Builder::new()
            .prefix(&self.temporary_prefix)
            .rand_bytes(RANDOM_LEN)
            .suffix(".tmp")
            .tempfile_in(self.directory())?;
        file.write_all(payload)?;
        file.as_file().sync_all()?;
        file.persist(&self.path)?;
        self.sync_directory()
    }

    fn sync_directory(&self) -> Result<()> {
        Ok(fs::File::open(self.directory())?.sync_all()?)
    }

    fn overwrite_without_text(&self) -> Result<()> {
        if self.metadata()?.is_some() {
            let file = fs::OpenOptions::new()
                .write(true)
                .truncate(true)
                .open(&self.path)?;
            file.sync_all()?;
        }
        Ok(())
    }

    fn remove(&self) -> Result<()> {
        match fs::remove_file(&self.path) {
            Ok(()) => self.sync_directory(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        }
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
                .is_some_and(|random| {
                    random.len() == RANDOM_LEN && random.bytes().all(|b| b.is_ascii_alphanumeric())
                })
    }

    fn clean_interrupted_writes(&self) -> Result<()> {
        let mut removed = false;
        for entry in fs::read_dir(self.directory())? {
            let entry = entry?;
            if entry.file_type()?.is_file() && self.owns_temporary(&entry.path()) {
                fs::remove_file(entry.path())?;
                removed = true;
            }
        }
        if removed {
            self.sync_directory()?;
        }
        Ok(())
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
        self.state.clean_interrupted_writes()?;
        self.facts.clean_interrupted_writes()?;
        let Some(Facts {
            id, received, held, ..
        }) = current
        else {
            return Ok(Saved::default());
        };
        let held = match held {
            HeldFacts::Reading => {
                self.state.remove()?;
                return Ok(Saved::default());
            }
            HeldFacts::Active { digest } => {
                if let Some(payload) = state.and_then(|_| fs::read(&self.state.path).ok())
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
        let payload = state.and_then(|_| fs::read(&self.state.path).ok());
        if payload.as_deref() != Some(&expected) {
            self.state.write(&expected)?;
        }
        Ok(Saved(Some(permission)))
    }

    fn invalidate_facts(&self) {
        let _ = self
            .facts
            .overwrite_without_text()
            .or_else(|_| self.facts.remove());
    }

    fn discard_state(&self) {
        let _ = self
            .state
            .remove()
            .or_else(|_| self.state.overwrite_without_text());
    }

    fn write_facts(&self, permission: &Permission, held: HeldFacts) -> Result<()> {
        let facts = Facts {
            format: 1,
            registration: self.registration,
            id: permission.id.clone(),
            received: permission.received,
            held,
        };
        if self.facts.write(&serde_json::to_vec(&facts)?).is_err() {
            self.invalidate_facts();
            self.discard_state();
            return Err(SAVE_ERROR.into());
        }
        Ok(())
    }

    pub fn begin_read(&self, permission: &Permission) -> Result<()> {
        self.write_facts(permission, HeldFacts::Reading)
    }

    pub fn redact_during_read(&self, permission: &Permission) -> Result<()> {
        self.write_state(&permission.encode()?, None)
    }

    pub fn save(&self, permission: &Permission) -> Result<()> {
        let payload = permission.encode()?;
        self.write_facts(permission, HeldFacts::from_held(&permission.held, &payload))?;
        if same_file(
            &self.state.metadata().ok().flatten(),
            &self.facts.metadata().ok().flatten(),
        ) {
            self.invalidate_facts();
            return Err(SAVE_ERROR.into());
        }
        let active = matches!(permission.held, Held::Active(_)).then_some(permission);
        self.write_state(&payload, active)
    }

    fn write_state(&self, payload: &[u8], active: Option<&Permission>) -> Result<()> {
        if self.state.write(payload).is_err() {
            if let Some(permission) = active {
                let _ = self.write_facts(permission, HeldFacts::Expired(Expiry::Clock));
            }
            self.discard_state();
            return Err(SAVE_ERROR.into());
        }
        Ok(())
    }
}
