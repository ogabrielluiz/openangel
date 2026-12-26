//! Rule 15: a restore of the store does not undo a stop or a removal.
//!
//! The record keeps what the person decided, in a file that a restore of the store leaves alone.
//! It is also where a new yes finds what it replaces and what stays out of it (rules 5 and 6).
//! Each change goes to the record first. A store that is behind the record catches up before
//! anything is read from it, so every answer comes from both.

use rusqlite::{Row, ToSql, Transaction};

use super::{
    engine::Writing,
    format::last_change,
    provenance::Position,
    requests::{carry_removals, end_request, open_requests},
    rows::{Millis, json, load_permission, revocation, stored},
    *,
};
use crate::{current::Memory, data_dir::Files};

/// The record's side of a change. The engine commits it before the store's side.
pub(super) struct Record<'a>(Transaction<'a>);

/// What the last yes to a question says about the next one.
#[derive(Default)]
pub(super) struct LastYes {
    /// The number of the yes in the record.
    change: i64,
    pub(super) removed: Vec<Exclusion>,
    pub(super) refused: RefusedTexts,
}

/// What the record says about one permission.
struct Kept {
    id: PermissionId,
    refused: RefusedTexts,
    highest_version: VersionNumber,
    aside: Option<Aside>,
    revocation: Option<Revocation>,
}

/// The person set the answer aside. They can do that again to take away a text that waits.
struct Aside {
    first_at: Timestamp,
    first_change: i64,
    last_change: i64,
}

impl<'a> Record<'a> {
    pub(super) fn begin(record: &'a mut Connection) -> rusqlite::Result<Self> {
        Ok(Self(record.transaction()?))
    }

    pub(super) fn commit(self, store: &Transaction<'_>) -> rusqlite::Result<()> {
        store.execute(
            "UPDATE known_record SET start = ?1, change = ?2 WHERE change <> ?2",
            last_change(&self.0, "about")?,
        )?;
        self.0.commit()
    }

    fn write(&self, sql: &str, params: impl rusqlite::Params) -> rusqlite::Result<()> {
        self.0.execute("UPDATE about SET change = change + 1", [])?;
        self.0.execute(sql, params)?;
        Ok(())
    }

    fn decided(
        &self,
        request: &RequestId,
        permission: Option<&PermissionId>,
    ) -> rusqlite::Result<()> {
        self.write(
            "INSERT INTO decisions (request_id, change, permission_id)
             VALUES (?1, (SELECT change FROM about), ?2)",
            params![request, permission],
        )
    }

    /// The request is over and has no permission.
    pub(super) fn not_shared(&self, request: &RequestId) -> rusqlite::Result<()> {
        self.decided(request, None)
    }

    pub(super) fn shared(
        &self,
        request: &Request,
        id: &PermissionId,
        removed: &[Exclusion],
        refused: &RefusedTexts,
    ) -> rusqlite::Result<()> {
        self.write(
            "INSERT INTO permissions
                 (id, change, client_id, topic, removed, refused, highest_version)
             VALUES (?1, (SELECT change FROM about), ?2, ?3, ?4, ?5, ?6)",
            params![
                id,
                request.company.id,
                request.topic(),
                serde_json::to_string(removed).expect("removals serialize"),
                provenance::encode_refused(refused),
                VersionNumber::ZERO
            ],
        )?;
        self.decided(&request.id, Some(id))
    }

    /// The permissions for the same question that nobody revoked. The store can have lost some.
    pub(super) fn not_revoked(&self, request: &Request) -> rusqlite::Result<Vec<PermissionId>> {
        self.0
            .prepare("SELECT id FROM permissions WHERE topic = ?1 AND revoked_at IS NULL")?
            .query_map([request.topic()], |row| stored(row, "id"))?
            .collect()
    }

    /// The last yes to the same question, however its permission ended.
    pub(super) fn last_yes(&self, request: &Request) -> rusqlite::Result<LastYes> {
        let last = self
            .0
            .query_row(
                "SELECT d.change, p.removed, p.refused
                 FROM decisions d JOIN permissions p ON p.id = d.permission_id
                 WHERE p.topic = ?1 ORDER BY d.change DESC LIMIT 1",
                [request.topic()],
                |row| {
                    Ok(LastYes {
                        change: stored(row, "change")?,
                        removed: json(row, "removed")?,
                        refused: json(row, "refused")?,
                    })
                },
            )
            .optional()?;
        Ok(last.unwrap_or_default())
    }

    /// A removal names its notes by number, so no later note gets the number of this one.
    pub(super) fn new_note(&self, number: i64) -> rusqlite::Result<()> {
        self.write("UPDATE about SET last_note = MAX(last_note, ?1)", [number])
    }

    fn last_note(&self) -> rusqlite::Result<i64> {
        self.0.query_row("SELECT last_note FROM about", [], |row| {
            stored(row, "last_note")
        })
    }

    /// Changes the row of a permission. The value is `?2`.
    fn update(&self, id: &PermissionId, set: &str, value: impl ToSql) -> rusqlite::Result<()> {
        self.write(
            &format!(
                "UPDATE permissions SET change = (SELECT change FROM about), {set} WHERE id = ?1"
            ),
            params![id, value],
        )
    }

    pub(super) fn new_version(
        &self,
        id: &PermissionId,
        version: VersionNumber,
    ) -> rusqlite::Result<()> {
        self.update(
            id,
            "highest_version = ?2, aside_at = NULL, aside_first = NULL, aside_last = NULL",
            version,
        )
    }

    pub(super) fn set_aside(&self, id: &PermissionId, at: Timestamp) -> rusqlite::Result<()> {
        self.update(
            id,
            "aside_at = IFNULL(aside_at, ?2),
             aside_first = IFNULL(aside_first, (SELECT change FROM about)),
             aside_last = (SELECT change FROM about)",
            Millis(at),
        )
    }

    pub(super) fn refused(&self, id: &PermissionId, texts: &RefusedTexts) -> rusqlite::Result<()> {
        self.update(id, "refused = ?2", provenance::encode_refused(texts))
    }

    /// The first end counts.
    pub(super) fn revoked(
        &self,
        id: &PermissionId,
        revocation: &Revocation,
    ) -> rusqlite::Result<()> {
        self.write(
            "UPDATE permissions SET change = (SELECT change FROM about),
                 revoked_at = ?2, replaced_by = ?3 WHERE id = ?1 AND revoked_at IS NULL",
            params![id, Millis(revocation.at), revocation.replaced_by],
        )
    }

    /// The permission that the last yes to the same question made. It can be this one. The store can
    /// have lost both. Fails if the person never said yes to this one.
    pub(super) fn last_for(&self, id: &PermissionId) -> Result<PermissionId> {
        self.0
            .query_row(
                "SELECT p.id FROM decisions d JOIN permissions p ON p.id = d.permission_id
                 WHERE p.topic = (SELECT topic FROM permissions WHERE id = ?1)
                 ORDER BY d.change DESC LIMIT 1",
                [id],
                |row| stored(row, "id"),
            )
            .optional()?
            .ok_or(Failure::Denied)
    }

    /// The company and the request that a permission belongs to.
    pub(super) fn origin(&self, id: &PermissionId) -> rusqlite::Result<(ClientId, RequestId)> {
        self.0.query_row(
            "SELECT p.client_id, d.request_id
             FROM permissions p JOIN decisions d ON d.permission_id = p.id WHERE p.id = ?1",
            [id],
            |row| Ok((stored(row, "client_id")?, stored(row, "request_id")?)),
        )
    }

    pub(super) fn refused_texts(&self, id: &PermissionId) -> rusqlite::Result<RefusedTexts> {
        self.0.query_row(
            "SELECT refused FROM permissions WHERE id = ?1",
            [id],
            |row| json(row, "refused"),
        )
    }

    pub(super) fn highest_version(&self, id: &PermissionId) -> rusqlite::Result<VersionNumber> {
        self.0.query_row(
            "SELECT highest_version FROM permissions WHERE id = ?1",
            [id],
            |row| stored(row, "highest_version"),
        )
    }

    fn changed_after(&self, change: i64) -> rusqlite::Result<Vec<Kept>> {
        self.0
            .prepare("SELECT * FROM permissions WHERE change > ?1 ORDER BY change")?
            .query_map([change], |row| {
                Ok(Kept {
                    id: stored(row, "id")?,
                    refused: json(row, "refused")?,
                    highest_version: stored(row, "highest_version")?,
                    aside: aside(row)?,
                    revocation: revocation(row)?,
                })
            })?
            .collect()
    }

    /// The outer option says whether the person decided, and the inner one whether that was a yes.
    fn decision(&self, request: &RequestId) -> rusqlite::Result<Option<Option<PermissionId>>> {
        self.0
            .query_row(
                "SELECT permission_id FROM decisions WHERE request_id = ?1",
                [request],
                |row| stored(row, "permission_id"),
            )
            .optional()
    }
}

fn aside(row: &Row<'_>) -> rusqlite::Result<Option<Aside>> {
    let Some(Millis(first_at)) = stored(row, "aside_at")? else {
        return Ok(None);
    };
    Ok(Some(Aside {
        first_at,
        first_change: stored(row, "aside_first")?,
        last_change: stored(row, "aside_last")?,
    }))
}

pub(super) fn behind(files: &Files) -> rusqlite::Result<bool> {
    let (_, known) = last_change(&files.store, "known_record")?;
    let (_, last) = last_change(&files.record, "about")?;
    Ok(known < last)
}

/// Repeats in the store what the record says and the store does not.
pub(super) fn catch_up(tx: &Writing<'_>, now: Timestamp) -> rusqlite::Result<()> {
    let (_, known) = last_change(tx, "known_record")?;
    for request in open_requests(tx)? {
        if let Some(permission) = tx.record.decision(&request.id)? {
            let subject = request.subject(permission.as_ref());
            end_request(tx, subject, now, Event::DecisionLost)?;
            continue;
        }
        let last = tx.record.last_yes(&request)?;
        // The person can have put back what an earlier yes left out.
        if last.change > known {
            carry_removals(tx, &request.id, &last.removed)?;
        }
    }
    skip_note_numbers(tx, tx.record.last_note()?)?;
    for mut kept in tx.record.changed_after(known)? {
        // The store can have lost the permission itself.
        let Some(permission) = load_permission(tx, &kept.id)? else {
            if let Some(revocation) = kept.revocation {
                answers::revoke_lost_in_store(tx, &kept.id, revocation)?;
            }
            continue;
        };
        provenance::save_refused_in_store(tx, &kept.id, &kept.refused)?;
        held::drop_refused(tx, &permission, &kept.refused, now)?;
        // A stop counts if the permission had not ended by then.
        let ended = kept
            .revocation
            .take_if(|ended| permission.status(ended.at) == Status::Active);
        if let Some(revocation) = ended {
            answers::revoke_in_store(tx, &permission, revocation)?;
        } else if permission.status(now) == Status::Active {
            catch_up_answer(tx, &permission, &kept, known, now)?;
        }
    }
    Ok(())
}

/// A new note must not take the number of a lost one.
fn skip_note_numbers(tx: &Transaction<'_>, through: i64) -> rusqlite::Result<()> {
    let raised = tx.execute(
        "UPDATE sqlite_sequence SET seq = MAX(seq, ?1) WHERE name = 'notes'",
        [through],
    )?;
    if raised == 0 {
        tx.execute(
            "INSERT INTO sqlite_sequence (name, seq) VALUES ('notes', ?1)",
            [through],
        )?;
    }
    Ok(())
}

fn catch_up_answer(
    tx: &Writing<'_>,
    permission: &Permission,
    kept: &Kept,
    known: i64,
    now: Timestamp,
) -> rusqlite::Result<()> {
    if let Some(aside) = &kept.aside {
        if aside.last_change > known {
            // The store may never have had this answer. The record has no time for a repeat.
            let first_at = (aside.first_change > known).then_some(aside.first_at);
            answers::set_aside_in_store(tx, permission, first_at, now)?;
        }
        return Ok(());
    }
    let id = &permission.id;
    let latest = answers::latest(tx, id)?;
    let newest_lost = latest.version != kept.highest_version;
    let asks_already = permission.waiting == Some(HoldReason::NewestLost);
    if !newest_lost || asks_already {
        return Ok(());
    }
    // The person sees the last text that the store has, and the company gets none until they choose.
    held::discard(tx, permission, now)?;
    let saved = provenance::load(tx, id)?;
    provenance::write(
        tx,
        id,
        Position::Nothing,
        Memory::compared(&saved.compared_notes),
    )?;
    let cited = provenance::cited(tx, id, latest.version)?;
    let draft = Draft::whole(latest.text.clone(), cited, saved.compared_notes);
    held::hold(
        tx,
        permission,
        &draft,
        latest.text,
        HoldReason::NewestLost,
        now,
    )
}
