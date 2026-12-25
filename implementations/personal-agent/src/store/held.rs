use super::{answers, provenance::Position, rows::stored, *};
use crate::{current::Memory, domain::HoldReason};

pub(crate) struct HeldText {
    pub(crate) id: String,
    pub(crate) text: AnswerText,
    pub(crate) reason: HoldReason,
    pub(crate) newest_note: i64,
}

/// What the person does with the text on their page. It can have stopped waiting since.
pub(crate) enum HeldDecision<'a> {
    /// The text with this id goes out if it still waits.
    Send(&'a str),
    /// These words stay out in any case. The number is that of the newest note behind them.
    Refuse(AnswerText, i64),
}

pub(crate) enum HeldOutcome {
    Done,
    /// The person approved a text that no longer waited for them.
    NotSent,
    /// The person refused a text that no longer waited for them.
    StaysOut,
    /// The person refused the text that the company can read.
    AlreadySent,
}

struct Saved {
    page: HeldText,
    draft: Draft,
    revision: i64,
}

fn load_saved(conn: &Connection, id: &PermissionId) -> Result<Option<Saved>> {
    let row: Option<(String, String, String, i64)> = conn
        .query_row(
            "SELECT id, draft, reason, revision FROM held_texts WHERE permission_id = ?1",
            [id],
            |row| {
                Ok((
                    stored(row, "id")?,
                    stored(row, "draft")?,
                    stored(row, "reason")?,
                    stored(row, "revision")?,
                ))
            },
        )
        .optional()?;
    row.map(|(id, draft, reason, revision)| {
        let draft: Draft = serde_json::from_str(&draft).map_err(|_| Failure::Internal)?;
        let reason = serde_json::from_str(&reason).map_err(|_| Failure::Internal)?;
        let page = HeldText {
            id,
            text: draft.answer().ok_or(Failure::Internal)?,
            reason,
            newest_note: draft.written_from.last().copied().unwrap_or(0),
        };
        Ok(Saved {
            page,
            draft,
            revision,
        })
    })
    .transpose()
}

pub(super) fn load(conn: &Connection, id: &PermissionId) -> Result<Option<HeldText>> {
    Ok(load_saved(conn, id)?.map(|saved| saved.page))
}

pub(super) fn hold(
    tx: &rusqlite::Transaction<'_>,
    facts: &PermissionFacts,
    id: String,
    draft: &Draft,
    reason: HoldReason,
    now: Timestamp,
) -> Result<()> {
    let text = draft.answer().ok_or(Failure::Internal)?;
    tx.execute(
        "INSERT INTO held_texts (permission_id, id, revision, draft, reason)
        VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            facts.permission.id,
            id,
            facts.saved.revision,
            serde_json::to_string(draft).expect("draft serializes"),
            serde_json::to_string(&reason).expect("reason serializes")
        ],
    )?;
    record(
        tx,
        (&facts.permission).into(),
        now,
        &Event::Held { id, text, reason },
    )?;
    Ok(())
}

pub(super) fn discard(
    tx: &rusqlite::Transaction<'_>,
    permission: &Permission,
    now: Timestamp,
) -> Result<()> {
    stop_waiting(tx, permission, now, |id| Event::HeldDiscarded { id })?;
    Ok(())
}

/// Takes away the text that waits, if there is one. The history says why.
fn stop_waiting(
    tx: &rusqlite::Transaction<'_>,
    permission: &Permission,
    now: Timestamp,
    why: impl FnOnce(String) -> Event,
) -> rusqlite::Result<()> {
    let id = tx
        .query_row(
            "DELETE FROM held_texts WHERE permission_id = ?1 RETURNING id",
            [&permission.id],
            |row| stored(row, "id"),
        )
        .optional()?;
    if let Some(id) = id {
        record(tx, permission.into(), now, &why(id))?;
    }
    Ok(())
}

fn send(
    tx: &rusqlite::Transaction<'_>,
    permission: &Permission,
    id: &str,
    now: Timestamp,
) -> Result<HeldOutcome> {
    let permission_id = &permission.id;
    let active = matches!(permission.state(now), PermissionState::KeepingCurrent);
    let revision = provenance::load(tx, permission_id)?.revision;
    let waiting = load_saved(tx, permission_id)?
        .filter(|held| active && held.page.id == id && held.revision == revision);
    let Some(held) = waiting else {
        // A second press on Send finds the text already sent.
        let sent = history::sent_version(tx, permission_id, id)?;
        let current = rows::load_current(tx, permission_id)?.map(|current| current.version);
        return Ok(if active && sent.is_some() && sent == current {
            HeldOutcome::Done
        } else {
            HeldOutcome::NotSent
        });
    };
    let version = answers::next_version(tx, permission_id)?;
    answers::append_version(
        tx,
        &permission.request,
        permission_id,
        version,
        held.page.text,
        now,
        answers::VersionSource::Approved(&held.draft.cited()),
    )?;
    provenance::write(
        tx,
        permission_id,
        Position::Current(version),
        Memory::compared(&held.draft.written_from),
    )?;
    stop_waiting(tx, permission, now, |id| Event::HeldSent { id, version })?;
    Ok(HeldOutcome::Done)
}

/// Rule 10: a refusal counts also when the text no longer waits. The agent writes again only after a
/// note that is newer than those behind the refused text.
fn refuse(
    tx: &rusqlite::Transaction<'_>,
    permission: &Permission,
    text: &str,
    newest_note: i64,
    now: Timestamp,
) -> Result<HeldOutcome> {
    let id = &permission.id;
    let waiting = load_saved(tx, id)?.filter(|held| held.page.text.as_str() == text);
    // The page can be older than the text that waits, and the same words can rest on newer notes.
    let newest_waiting = waiting.as_ref().map_or(0, |held| held.page.newest_note);
    let mut refused = provenance::load(tx, id)?.refused;
    let behind = refused.entry(text.to_owned()).or_default();
    *behind = newest_note.max(newest_waiting).max(*behind);
    provenance::write_refused(tx, id, &refused)?;

    if waiting.is_some() {
        stop_waiting(tx, permission, now, |id| Event::HeldDropped { id })?;
        return Ok(HeldOutcome::Done);
    }
    let active = permission.status(now) == Status::Active;
    let current = rows::load_current(tx, id)?;
    let readable = active && current.is_some_and(|current| current.text.as_str() == text);
    Ok(if readable {
        HeldOutcome::AlreadySent
    } else {
        HeldOutcome::StaysOut
    })
}

impl Store {
    pub(crate) fn decide_held(
        &self,
        _: &Change,
        id: &PermissionId,
        decision: HeldDecision<'_>,
    ) -> Result<HeldOutcome> {
        self.0.write(|tx, now| {
            let permission = rows::load_permission(tx, id)?.ok_or(Failure::Denied)?;
            match decision {
                HeldDecision::Send(held) => send(tx, &permission, held, now),
                HeldDecision::Refuse(text, newest_note) => {
                    refuse(tx, &permission, text.as_str(), newest_note, now)
                }
            }
        })
    }
}
