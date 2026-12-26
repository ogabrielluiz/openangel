use rusqlite::params;

use super::provenance::{Position, SavedInputs};
use crate::current::{self, Memory};

use super::{
    answers::{VersionSource, active_permission, publish},
    rows::{
        Millis, active_for, list_permissions, load_company, load_current, load_permission, stored,
        version,
    },
    *,
};

pub(crate) struct ReadRecord {
    pub(crate) at: Timestamp,
    pub(crate) version: Option<VersionNumber>,
}

pub(crate) struct PermissionFacts {
    pub(crate) permission: Permission,
    /// The active permission for the same question, when this one has ended.
    pub(crate) newer: Option<Permission>,
    pub(crate) now: Timestamp,
    pub(crate) standing: Standing,
    pub(super) latest_effective_at: Timestamp,
    pub(super) last_asked: Option<Timestamp>,
    pub(super) saved: SavedInputs,
    pub(crate) held: Option<HeldText>,
    pub(crate) removed: Vec<Exclusion>,
    pub(crate) reads: Vec<ReadRecord>,
}

pub(crate) enum Standing {
    Answer {
        version: Version,
        cited: NoteIds,
    },
    Aside {
        at: Timestamp,
    },
    /// A restore lost the newest text, and the person has not chosen another.
    NewestLost,
}

impl Standing {
    pub(super) fn position(&self) -> Position {
        match self {
            Self::Answer { version, .. } => Position::Current(version.version),
            Self::Aside { .. } | Self::NewestLost => Position::Nothing,
        }
    }
}

pub(crate) enum StopOutcome {
    Ended,
    /// Rule 15: only the record has the stop, because the store has lost the permission.
    EndedInRecord,
    /// Rule 7: this one had already ended, and a newer permission for the same question goes on.
    NewerGoesOn(PermissionId),
}

impl PermissionFacts {
    pub(super) fn eligible(&self) -> bool {
        current::eligible(self.permission.state(self.now), self.held.is_some())
    }
}

impl Store {
    pub(crate) fn permission_facts(&self, id: &PermissionId) -> Result<PermissionFacts> {
        self.0.read(|conn, now| permission_facts(conn, id, now))
    }
}

pub(super) fn permission_facts(
    conn: &Connection,
    id: &PermissionId,
    now: Timestamp,
) -> Result<PermissionFacts> {
    let permission = load_permission(conn, id)?.ok_or(Failure::Denied)?;
    let reads = history::recent_reads(conn, id)?;
    let saved = provenance::load(conn, id)?;
    let standing = if let Some(version) = load_current(conn, id)? {
        let cited = provenance::cited(conn, id, version.version)?;
        Standing::Answer { version, cited }
    } else {
        match history::set_aside_at(conn, id)? {
            Some(at) if permission.waiting != Some(HoldReason::NewestLost) => {
                Standing::Aside { at }
            }
            _ => Standing::NewestLost,
        }
    };
    let removed = provenance::removed(conn, id)?;
    let newer = match permission.status(now) {
        Status::Active => None,
        Status::Revoked | Status::Expired => active_for(conn, &permission.request, now)?,
    };
    Ok(PermissionFacts {
        permission,
        newer,
        now,
        standing,
        latest_effective_at: answers::latest(conn, id)?.effective_at,
        last_asked: history::last_asked_at(conn, id)?,
        saved,
        held: held::load(conn, id)?,
        removed,
        reads,
    })
}

impl Store {
    pub(crate) fn revoke(&self, _: &Change, id: &PermissionId) -> Result<StopOutcome> {
        self.0.write(|tx, now| {
            let revocation = Revocation {
                at: now,
                replaced_by: None,
            };
            let active = |permission: &Permission| permission.status(now) == Status::Active;
            let pressed = load_permission(tx, id)?;
            if let Some(permission) = pressed.as_ref().filter(|pressed| active(pressed)) {
                answers::revoke(tx, permission, revocation)?;
                return Ok(StopOutcome::Ended);
            }
            let last = tx.record.last_for(id)?;
            match load_permission(tx, &last)? {
                Some(newer) if active(&newer) => return Ok(StopOutcome::NewerGoesOn(last)),
                Some(_) => {}
                None => answers::revoke_lost(tx, &last, revocation)?,
            }
            Ok(match pressed {
                Some(_) => StopOutcome::Ended,
                None => StopOutcome::EndedInRecord,
            })
        })
    }

    pub(crate) fn history(&self, after: i64, limit: u32) -> Result<HistoryPage> {
        self.0.read(|conn, _| history::page(conn, after, limit))
    }

    pub(crate) fn register(
        &self,
        _: &Change,
        id: &ClientId,
        name: Line,
        return_address: ReturnAddress,
    ) -> Result<String> {
        self.0.write(|tx, _| {
            if load_company(tx, id)?.is_some() {
                return Err(Failure::Conflict);
            }
            let secret = format!("oa_cs_{}", self.0.ids.opaque());
            tx.execute(
                "INSERT INTO clients (id, name, secret_hash, return_address)
                 VALUES (?1, ?2, ?3, ?4)",
                params![id, name, digest(&secret), return_address],
            )?;
            Ok(secret)
        })
    }

    pub(crate) fn add_note(&self, _: &Change, text: String) -> Result<PrivateNote> {
        self.0.write(|tx, now| {
            let note = PrivateNote {
                id: self.0.ids.opaque(),
                text,
                created_at: now,
            };
            tx.execute(
                "INSERT INTO notes (id, text, created_at) VALUES (?1, ?2, ?3)",
                params![note.id, note.text, Millis(note.created_at)],
            )?;
            tx.record.new_note(tx.last_insert_rowid())?;
            Ok(note)
        })
    }

    pub(crate) fn notes(&self) -> Result<Vec<PrivateNote>> {
        self.0.read(|conn, _| {
            let mut statement =
                conn.prepare("SELECT id, text, created_at FROM notes ORDER BY rowid")?;
            Ok(statement
                .query_map([], |row| {
                    Ok(PrivateNote {
                        id: stored(row, "id")?,
                        text: stored(row, "text")?,
                        created_at: stored::<Millis>(row, "created_at")?.0,
                    })
                })?
                .collect::<rusqlite::Result<_>>()?)
        })
    }

    pub(crate) fn revise(
        &self,
        _: &Change,
        id: &PermissionId,
        text: AnswerText,
    ) -> Result<VersionNumber> {
        self.0.write(|tx, now| {
            let permission = active_permission(tx, id, now)?;
            held::discard(tx, &permission, now)?;
            let removed = provenance::removed(tx, id)?;
            let written_from = provenance::inputs(tx, &taken_out(&removed))?;
            publish(
                tx,
                &permission.request,
                id,
                text,
                now,
                VersionSource::Typed,
                Memory::compared(&written_from),
            )
        })
    }

    pub(crate) fn set_aside(&self, _: &Change, id: &PermissionId) -> Result<()> {
        self.0.write(|tx, now| {
            match load_permission(tx, id)? {
                Some(permission) if permission.status(now) == Status::Active => {
                    answers::set_aside(tx, &permission, now)?;
                }
                // Rule 15: this counts also when the store has lost the permission.
                None if tx.record.last_for(id)? == *id => tx.record.set_aside(id, now)?,
                _ => return Err(Failure::Denied),
            }
            Ok(())
        })
    }

    pub(crate) fn versions(&self, id: &PermissionId) -> Result<Vec<Version>> {
        self.0.read(|conn, _| {
            if load_permission(conn, id)?.is_none() {
                return Err(Failure::Denied);
            }
            let mut statement = conn.prepare(
                "SELECT version, text, effective_at, author FROM answer_versions
             WHERE permission_id = ?1 ORDER BY version",
            )?;
            Ok(statement
                .query_map([id], version)?
                .collect::<rusqlite::Result<_>>()?)
        })
    }

    pub(crate) fn permissions(
        &self,
        status: Option<Status>,
    ) -> Result<(Vec<Permission>, Timestamp)> {
        self.0.read(|conn, now| {
            let permissions = list_permissions(conn)?
                .into_iter()
                .filter(|p| status.is_none_or(|status| p.status(now) == status))
                .collect();
            Ok((permissions, now))
        })
    }
}
