use rusqlite::{Transaction, types::Type};

use super::{
    engine::Writing,
    rows::{json, load_current, stored},
    *,
};
use crate::current::Memory;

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
    /// These words stay out in any case.
    Refuse {
        words: AnswerText,
        /// The number of the newest note behind the words.
        newest_note: i64,
        /// The page asked about a lost text, and said that a no sets the answer aside.
        sets_aside: bool,
    },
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

fn load_saved(conn: &Connection, id: &PermissionId) -> rusqlite::Result<Option<Saved>> {
    conn.query_row(
        "SELECT id, draft, reason, revision FROM held_texts WHERE permission_id = ?1",
        [id],
        |row| {
            let draft: Draft = json(row, "draft")?;
            let text = draft.answer().ok_or_else(|| {
                let empty = "a text that waits for the person is empty".into();
                rusqlite::Error::FromSqlConversionFailure(1, Type::Text, empty)
            })?;
            Ok(Saved {
                page: HeldText {
                    id: stored(row, "id")?,
                    text,
                    reason: stored(row, "reason")?,
                    newest_note: draft.written_from.last().copied().unwrap_or(0),
                },
                draft,
                revision: stored(row, "revision")?,
            })
        },
    )
    .optional()
}

pub(super) fn load(conn: &Connection, id: &PermissionId) -> rusqlite::Result<Option<HeldText>> {
    Ok(load_saved(conn, id)?.map(|saved| saved.page))
}

pub(super) fn hold(
    tx: &Writing<'_>,
    permission: &Permission,
    draft: &Draft,
    text: AnswerText,
    reason: HoldReason,
    now: Timestamp,
) -> rusqlite::Result<()> {
    let id = format!("h_{}", tx.ids.opaque());
    tx.execute(
        "INSERT INTO held_texts (permission_id, id, revision, draft, reason)
        SELECT id, ?2, revision, ?3, ?4 FROM permissions WHERE id = ?1",
        params![
            permission.id,
            id,
            serde_json::to_string(draft).expect("draft serializes"),
            reason,
        ],
    )?;
    record(
        tx,
        permission.into(),
        now,
        &Event::Held { id, text, reason },
    )
}

pub(super) fn discard(
    tx: &Transaction<'_>,
    permission: &Permission,
    now: Timestamp,
) -> rusqlite::Result<()> {
    stop_waiting(tx, permission, now, |id| Event::HeldDiscarded { id })
}

/// Takes away the text that waits, if there is one. The history says why.
fn stop_waiting(
    tx: &Transaction<'_>,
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

/// For a store that catches up with the record. The person can have refused the text that waits in
/// it. The question about a lost text stands all the same (rule 10).
pub(super) fn drop_refused(
    tx: &Transaction<'_>,
    permission: &Permission,
    refused: &RefusedTexts,
    now: Timestamp,
) -> rusqlite::Result<()> {
    let page = load(tx, &permission.id)?.filter(|page| page.reason != HoldReason::NewestLost);
    if page.is_some_and(|page| refused.contains_key(page.text.as_str())) {
        stop_waiting(tx, permission, now, |id| Event::HeldDropped { id })?;
    }
    Ok(())
}

fn send(
    tx: &Writing<'_>,
    permission_id: &PermissionId,
    id: &str,
    now: Timestamp,
) -> Result<HeldOutcome> {
    let permission = rows::load_permission(tx, permission_id)?.ok_or(Failure::Denied)?;
    let active = permission.status(now) == Status::Active;
    let revision = provenance::load(tx, permission_id)?.revision;
    let waiting = load_saved(tx, permission_id)?
        .filter(|held| active && held.page.id == id && held.revision == revision);
    let Some(held) = waiting else {
        // A second press on Send finds the text already sent.
        let sent = history::sent_version(tx, permission_id, id)?;
        let current = load_current(tx, permission_id)?.map(|current| current.version);
        return Ok(if active && sent.is_some() && sent == current {
            HeldOutcome::Done
        } else {
            HeldOutcome::NotSent
        });
    };
    let version = answers::publish(
        tx,
        &permission.request,
        permission_id,
        held.page.text,
        now,
        answers::VersionSource::Approved(&held.draft.cited()),
        Memory::compared(&held.draft.written_from),
    )?;
    stop_waiting(tx, &permission, now, |id| Event::HeldSent { id, version })?;
    Ok(HeldOutcome::Done)
}

/// Rule 10: a refusal counts also when the text no longer waits. Until the person approves that text,
/// the agent writes again only after a note that is newer than those behind it. After a newer yes to
/// the same question the refusal counts there. Rule 15: it counts also when the store has lost the
/// permission, and so does setting the answer aside.
fn refuse(
    tx: &Writing<'_>,
    pressed: &PermissionId,
    text: &str,
    newest_note: i64,
    sets_aside: bool,
    now: Timestamp,
) -> Result<HeldOutcome> {
    let last = tx.record.last_for(pressed)?;
    let same_permission = last == *pressed;
    // Only a page that asked about this permission's lost text can set its answer aside (rule 1).
    let can_set_aside = sets_aside && same_permission;
    let waiting = load(tx, &last)?.filter(|held| {
        (can_set_aside || held.reason != HoldReason::NewestLost) && held.text.as_str() == text
    });
    // The page can be older than the text that waits, and the same words can rest on newer notes.
    let newest_waiting = waiting.as_ref().map_or(0, |held| held.newest_note);
    let mut refused = tx.record.refused_texts(&last)?;
    let behind = refused.entry(text.to_owned()).or_default();
    *behind = newest_note.max(newest_waiting).max(*behind);
    provenance::save_refused(tx, &last, &refused)?;

    let Some(permission) = rows::load_permission(tx, &last)? else {
        if can_set_aside {
            tx.record.set_aside(&last, now)?;
        }
        return Ok(HeldOutcome::StaysOut);
    };
    let Some(held) = waiting else {
        let active = permission.status(now) == Status::Active;
        let current = load_current(tx, &last)?;
        let readable = active && current.is_some_and(|current| current.text.as_str() == text);
        return Ok(if readable {
            HeldOutcome::AlreadySent
        } else {
            HeldOutcome::StaysOut
        });
    };
    stop_waiting(tx, &permission, now, |id| Event::HeldDropped { id })?;
    if held.reason == HoldReason::NewestLost {
        // There is no text left that the person approved.
        answers::set_aside(tx, &permission, now)?;
    }
    Ok(if same_permission {
        HeldOutcome::Done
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
        self.0.write(|tx, now| match decision {
            HeldDecision::Send(held_id) => send(tx, id, held_id, now),
            HeldDecision::Refuse {
                words,
                newest_note,
                sets_aside,
            } => refuse(tx, id, words.as_str(), newest_note, sets_aside, now),
        })
    }
}
