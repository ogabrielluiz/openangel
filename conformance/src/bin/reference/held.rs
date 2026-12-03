use std::{
    fs,
    io::{self, Write},
    path::Path,
};

use chrono::{DateTime, Utc};
use openangel_conformance::{HeldState, Outcome, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::protocol::{Answer, Reply};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Expiry {
    Clock,
    Permission,
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Held {
    #[default]
    None,
    Active(Answer),
    Expired(Expiry),
    Cleared,
    Revoked,
}

impl Held {
    pub fn report(&self) -> Value {
        let (state, answer) = match self {
            Self::None => (HeldState::None, None),
            Self::Active(answer) => (HeldState::Active, Some(answer)),
            Self::Expired(_) => (HeldState::Expired, None),
            Self::Cleared => (HeldState::Cleared, None),
            Self::Revoked => (HeldState::Revoked, None),
        };
        json!({
            "state": state,
            "paragraph": answer.map(|answer| &answer.text),
            "version": answer.map(|answer| answer.version),
            "useBy": answer.map(|answer| answer.use_by),
        })
    }

    pub fn terminal(&self) -> Option<Outcome> {
        match self {
            Self::Revoked => Some(Outcome::Revoked),
            Self::Expired(Expiry::Permission) => Some(Outcome::PermissionExpired),
            _ => None,
        }
    }
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Saved(pub Option<Permission>);

#[derive(Clone, PartialEq, Eq)]
pub struct Permission {
    pub id: String,
    pub received: u64,
    pub held: Held,
}

#[derive(Serialize, Deserialize)]
struct StateFile {
    permission: Option<String>,
    received: u64,
    held: Held,
}

const TEMP_PREFIX: &str = ".oa-state-";

fn directory(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

impl Saved {
    pub fn clean_interrupted_writes(path: &Path) -> Result<()> {
        let directory = directory(path);
        fs::create_dir_all(directory)?;
        for entry in fs::read_dir(directory)? {
            let entry = entry?;
            if entry.file_type()?.is_file()
                && entry.file_name().to_string_lossy().starts_with(TEMP_PREFIX)
            {
                fs::remove_file(entry.path())?;
            }
        }
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self> {
        match fs::read(path) {
            Ok(bytes) => {
                let state: StateFile = serde_json::from_slice(&bytes)?;
                match state.permission {
                    Some(id) => Ok(Self(Some(Permission {
                        id,
                        received: state.received,
                        held: state.held,
                    }))),
                    None if state.received == 0 && state.held == Held::None => Ok(Self::default()),
                    None => Err("stored state has no permission id".into()),
                }
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error.into()),
        }
    }

    pub fn held(&self) -> &Held {
        self.0
            .as_ref()
            .map_or(&Held::None, |permission| &permission.held)
    }

    pub fn connected(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|permission| permission.held.terminal().is_none())
    }
}

impl Permission {
    pub fn new(id: String) -> Self {
        Self {
            id,
            received: 0,
            held: Held::None,
        }
    }

    pub fn write(&self, path: &Path) -> Result<()> {
        let directory = directory(path);
        let mut file = tempfile::Builder::new()
            .prefix(TEMP_PREFIX)
            .tempfile_in(directory)?;
        let state = StateFile {
            permission: Some(self.id.clone()),
            received: self.received,
            held: self.held.clone(),
        };
        serde_json::to_writer(&mut file, &state)?;
        file.flush()?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        fs::File::open(directory)?.sync_all()?;
        Ok(())
    }

    pub fn apply(
        &self,
        reply: Option<Reply>,
        now: DateTime<Utc>,
        ignore_clock: bool,
    ) -> (Self, Outcome) {
        let mut next = self.clone();
        let (held, outcome) = match reply {
            Some(Reply::Active(answer)) => {
                let mut outcome = Outcome::Updated;
                if let Held::Active(old) = &self.held {
                    if answer.version < old.version
                        || (answer.version == old.version && answer.text != old.text)
                    {
                        return (next, Outcome::Unreachable);
                    }
                    if answer.version == old.version {
                        outcome = Outcome::Unchanged;
                    }
                }
                next.received = next.received.max(answer.version);
                let held = if !ignore_clock && answer.use_by <= now {
                    Held::Expired(Expiry::Clock)
                } else {
                    Held::Active(answer)
                };
                (held, outcome)
            }
            Some(Reply::Empty) => (Held::Cleared, Outcome::Cleared),
            Some(Reply::Revoked) => (Held::Revoked, Outcome::Revoked),
            Some(Reply::Expired) => (
                Held::Expired(Expiry::Permission),
                Outcome::PermissionExpired,
            ),
            None => return (next, Outcome::Unreachable),
        };
        next.held = held;
        (next, outcome)
    }
}
