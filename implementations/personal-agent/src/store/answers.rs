use rusqlite::Transaction;

use super::{
    engine::Writing,
    provenance::Position,
    rows::{Millis, load_current, load_permission, version},
    *,
};
use crate::current::{self, Memory};

pub(super) fn revoke(
    tx: &Writing<'_>,
    permission: &Permission,
    revocation: Revocation,
) -> rusqlite::Result<()> {
    tx.record.revoked(&permission.id, &revocation)?;
    revoke_in_store(tx, permission, revocation)
}

/// For a store that catches up with the record.
pub(super) fn revoke_in_store(
    tx: &Transaction<'_>,
    permission: &Permission,
    revocation: Revocation,
) -> rusqlite::Result<()> {
    let at = revocation.at;
    tx.execute(
        "UPDATE permissions SET revoked_at = ?1, replaced_by = ?2 WHERE id = ?3",
        params![Millis(at), revocation.replaced_by, permission.id],
    )?;
    held::discard(tx, permission, at)?;
    record(tx, permission.into(), at, &revocation.into())
}

/// For a permission that is not in the store. A newer copy of the store can bring it back.
pub(super) fn revoke_lost(
    tx: &Writing<'_>,
    id: &PermissionId,
    revocation: Revocation,
) -> rusqlite::Result<()> {
    tx.record.revoked(id, &revocation)?;
    revoke_lost_in_store(tx, id, revocation)
}

/// For a store that catches up with the record.
pub(super) fn revoke_lost_in_store(
    tx: &Writing<'_>,
    id: &PermissionId,
    revocation: Revocation,
) -> rusqlite::Result<()> {
    if history::says_ended(tx, id)? {
        // It went away because nobody read it in time, or this is a second press.
        return Ok(());
    }
    let (client, request) = tx.record.origin(id)?;
    let subject = Subject {
        client: &client,
        request: &request,
        permission: Some(id),
    };
    record(tx, subject, revocation.at, &revocation.into())
}

fn is_aside(conn: &Connection, permission: &Permission) -> rusqlite::Result<bool> {
    Ok(permission.waiting != Some(HoldReason::NewestLost)
        && load_current(conn, &permission.id)?.is_none())
}

pub(super) fn set_aside(
    tx: &Writing<'_>,
    permission: &Permission,
    now: Timestamp,
) -> rusqlite::Result<()> {
    tx.record.set_aside(&permission.id, now)?;
    let first_at = (!is_aside(tx, permission)?).then_some(now);
    set_aside_in_store(tx, permission, first_at, now)
}

/// For a store that catches up with the record. `first_at` is when the person set the answer aside. If
/// the store has that already, it is `None`, and only a text that waits goes away.
pub(super) fn set_aside_in_store(
    tx: &Transaction<'_>,
    permission: &Permission,
    first_at: Option<Timestamp>,
    now: Timestamp,
) -> rusqlite::Result<()> {
    let id = &permission.id;
    let saved = provenance::load(tx, id)?;
    let aside_before_receipt = current::aside_before_receipt(
        saved.aside_before_receipt,
        first_at.is_some(),
        permission.connection,
    );
    provenance::write(
        tx,
        id,
        Position::Nothing,
        Memory {
            aside_before_receipt,
            ..Memory::compared(&saved.compared_notes)
        },
    )?;
    held::discard(tx, permission, first_at.unwrap_or(now))?;
    if let Some(at) = first_at {
        record(tx, permission.into(), at, &Event::SetAside)?;
    }
    Ok(())
}

pub(super) fn active_permission(
    conn: &Connection,
    id: &PermissionId,
    now: Timestamp,
) -> Result<Permission> {
    load_permission(conn, id)?
        .filter(|permission| permission.status(now) == Status::Active)
        .ok_or(Failure::Denied)
}

/// The last version that the store has. A store that came back can lack newer ones.
pub(super) fn latest(conn: &Connection, id: &PermissionId) -> rusqlite::Result<Version> {
    conn.query_row(
        "SELECT version, text, effective_at, author FROM answer_versions
         WHERE permission_id = ?1 ORDER BY version DESC LIMIT 1",
        [id],
        version,
    )
}

pub(super) enum VersionSource<'a> {
    Approved(&'a NoteIds),
    Typed,
    Agent(&'a NoteIds),
}

pub(super) fn publish(
    tx: &Writing<'_>,
    request: &Request,
    id: &PermissionId,
    text: AnswerText,
    effective_at: Timestamp,
    source: VersionSource<'_>,
    memory: Memory<'_>,
) -> Result<VersionNumber> {
    let highest = tx.record.highest_version(id)?;
    let version = highest.next().ok_or(Failure::Internal)?;
    let none = NoteIds::new();
    let (author, typed, cited) = match source {
        VersionSource::Approved(cited) => (Author::Person, false, cited),
        VersionSource::Typed => (Author::Person, true, &none),
        VersionSource::Agent(cited) => (Author::PersonalAgent, false, cited),
    };
    tx.record.new_version(id, version)?;
    tx.execute(
        "INSERT INTO answer_versions (permission_id, version, text, effective_at, author, typed, cited)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![id, version, text, Millis(effective_at), author, typed, provenance::encode(cited)],
    )?;
    let mut refused = provenance::load(tx, id)?.refused;
    if refused.remove(text.as_str()).is_some() {
        provenance::save_refused(tx, id, &refused)?;
    }
    record(
        tx,
        request.subject(Some(id)),
        effective_at,
        &Event::Version {
            version,
            text,
            author,
        },
    )?;
    provenance::write(tx, id, Position::Current(version), memory)?;
    Ok(version)
}

pub(super) fn record_read_state(
    tx: &rusqlite::Transaction<'_>,
    id: &PermissionId,
    highest_sent: VersionNumber,
    highest_received: VersionNumber,
) -> rusqlite::Result<()> {
    tx.execute(
        "UPDATE permissions SET highest_sent = ?1, connection = ?2 WHERE id = ?3",
        params![
            highest_sent,
            ConnectionState::Connected { highest_received },
            id
        ],
    )?;
    Ok(())
}
