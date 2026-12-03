use super::{rows::stored, *};

use crate::current::Memory;

pub(super) struct SavedInputs {
    pub(super) compared_notes: NoteIds,
    pub(super) typed: bool,
    pub(super) aside_before_receipt: bool,
    pub(super) revision: i64,
    pub(super) empty_reply_notes: Option<NoteIds>,
}

pub(super) fn load(conn: &Connection, id: &PermissionId) -> Result<SavedInputs> {
    conn.query_row(
        "SELECT p.compared_notes, p.revision, p.aside_before_receipt, p.empty_reply_notes,
            EXISTS(SELECT 1 FROM answer_versions v WHERE v.permission_id = p.id AND v.typed) AS typed
         FROM permissions p WHERE p.id = ?1",
        [id],
        |row| {
            Ok(SavedInputs {
                compared_notes: decode(&stored::<String>(row, "compared_notes")?)?,
                typed: stored(row, "typed")?,
                aside_before_receipt: stored(row, "aside_before_receipt")?,
                revision: stored(row, "revision")?,
                empty_reply_notes: stored::<Option<String>>(row, "empty_reply_notes")?
                    .as_deref().map(decode).transpose()?,
            })
        },
    ).map_err(Into::into)
}

#[derive(Clone, Copy)]
pub(super) enum Position {
    Current(VersionNumber),
    Aside,
}

pub(super) fn write(
    tx: &rusqlite::Transaction<'_>,
    id: &PermissionId,
    position: Position,
    memory: Memory<'_>,
) -> rusqlite::Result<()> {
    let current = match position {
        Position::Current(version) => Some(version),
        Position::Aside => None,
    };
    tx.execute(
        "UPDATE permissions SET current_version = ?1, compared_notes = ?2,
            revision = revision + ?3, aside_before_receipt = ?4, empty_reply_notes = ?5
         WHERE id = ?6",
        params![
            current,
            encode(memory.compared_notes),
            memory.advance_revision,
            memory.aside_before_receipt,
            memory.empty_reply_notes.map(encode),
            id
        ],
    )?;
    Ok(())
}

pub(super) fn cited(
    conn: &Connection,
    id: &PermissionId,
    version: VersionNumber,
) -> Result<NoteIds> {
    Ok(conn.query_row(
        "SELECT cited FROM answer_versions WHERE permission_id = ?1 AND version = ?2",
        params![id, version],
        |row| decode(&stored::<String>(row, "cited")?),
    )?)
}

pub(super) fn removed(conn: &Connection, id: &PermissionId) -> Result<Vec<Exclusion>> {
    conn.prepare(
        "SELECT text, notes FROM removed_sentences WHERE permission_id = ?1 ORDER BY position",
    )?
    .query_map([id], |row| {
        Ok((
            stored::<String>(row, "text")?,
            stored::<String>(row, "notes")?,
        ))
    })?
    .map(|row| {
        let (text, ids) = row?;
        Ok(Exclusion {
            text,
            notes: decode(&ids)?,
        })
    })
    .collect()
}

pub(super) fn notes_at(
    conn: &Connection,
    numbers: &NoteIds,
) -> Result<Vec<crate::ports::DraftNote>> {
    let mut statement = conn.prepare("SELECT text FROM notes WHERE number = ?1")?;
    numbers
        .iter()
        .map(|&number| {
            let text = statement.query_row([number], |row| stored(row, "text"))?;
            Ok(crate::ports::DraftNote { number, text })
        })
        .collect()
}

pub(super) fn encode(ids: &NoteIds) -> String {
    serde_json::to_string(ids).expect("note ids serialize")
}

fn decode(raw: &str) -> rusqlite::Result<NoteIds> {
    serde_json::from_str(raw).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
    })
}

pub(super) fn inputs(conn: &Connection, excluded: &NoteIds) -> Result<NoteIds> {
    Ok(draft_notes(conn, excluded, &NoteIds::new())?
        .into_iter()
        .map(|note| note.number)
        .collect())
}

pub(super) fn draft_notes(
    conn: &Connection,
    removed: &NoteIds,
    cited: &NoteIds,
) -> Result<Vec<crate::ports::DraftNote>> {
    use crate::{
        model::{NOTE_CHARS, NOTE_LIMIT},
        ports::DraftNote,
    };

    let mut notes = Vec::new();
    let mut first = NoteIds::new();
    let mut cited_room = NOTE_CHARS / 2;
    let mut cited_note = conn.prepare("SELECT text FROM notes WHERE number = ?1")?;
    for &number in cited.iter().rev().filter(|id| !removed.contains(id)) {
        if notes.len() == (NOTE_LIMIT / 2) as usize {
            break;
        }
        let text: String = cited_note.query_row([number], |row| stored(row, "text"))?;
        let Some(left) = cited_room.checked_sub(text.chars().count()) else {
            continue;
        };
        cited_room = left;
        first.insert(number);
        notes.push(DraftNote { number, text });
    }
    let mut remaining = NOTE_CHARS - (NOTE_CHARS / 2 - cited_room);
    let mut statement = conn.prepare("SELECT number, text FROM notes ORDER BY number DESC")?;
    let mut rows = statement.query([])?;
    while notes.len() < NOTE_LIMIT as usize && remaining > 0 {
        let Some(row) = rows.next()? else { break };
        let number = stored(row, "number")?;
        if removed.contains(&number) {
            continue;
        }
        if first.contains(&number) {
            continue;
        }
        let text: String = stored(row, "text")?;
        let Some(left) = remaining.checked_sub(text.chars().count()) else {
            continue;
        };
        notes.push(DraftNote { number, text });
        remaining = left;
    }
    notes.sort_unstable_by_key(|note| note.number);
    Ok(notes)
}
