use rusqlite::Transaction;

use super::{
    rows::{Millis, load_permission, stored},
    *,
};

pub(super) fn revoke(tx: &Transaction<'_>, permission: &Permission, now: Timestamp) -> Result<()> {
    tx.execute(
        "UPDATE permissions SET revoked_at = ?1 WHERE id = ?2",
        params![Millis(now), permission.id],
    )?;
    held::discard(tx, permission, now)?;
    Ok(record(tx, permission.into(), now, &Event::Revoked)?)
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

pub(super) fn next_version(conn: &Connection, id: &PermissionId) -> Result<VersionNumber> {
    let latest: VersionNumber = conn.query_row(
        "SELECT MAX(version) AS latest_version FROM answer_versions WHERE permission_id = ?1",
        [id],
        |row| stored(row, "latest_version"),
    )?;
    latest.next().ok_or(Failure::Internal)
}

pub(super) enum VersionSource<'a> {
    Approved(&'a NoteIds),
    Typed,
    Agent(&'a NoteIds),
}

pub(super) fn append_version(
    tx: &Transaction<'_>,
    request: &Request,
    id: &PermissionId,
    version: VersionNumber,
    text: AnswerText,
    effective_at: Timestamp,
    source: VersionSource<'_>,
) -> rusqlite::Result<()> {
    let none = NoteIds::new();
    let (author, typed, cited) = match source {
        VersionSource::Approved(cited) => (Author::Person, false, cited),
        VersionSource::Typed => (Author::Person, true, &none),
        VersionSource::Agent(cited) => (Author::PersonalAgent, false, cited),
    };
    tx.execute(
        "INSERT INTO answer_versions (permission_id, version, text, effective_at, author, typed, cited)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![id, version, text, Millis(effective_at), author, typed, provenance::encode(cited)],
    )?;
    let mut refused = provenance::load(tx, id)?.refused;
    if refused.remove(text.as_str()).is_some() {
        provenance::write_refused(tx, id, &refused)?;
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
    )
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
