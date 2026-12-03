use super::{answers, rows::stored, *};
use crate::domain::HoldReason;

pub(crate) struct HeldText {
    pub(crate) id: String,
    pub(crate) text: AnswerText,
    pub(crate) reason: HoldReason,
}

pub(crate) enum HeldDecision {
    Send,
    Drop,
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
        let text = draft.answer().ok_or(Failure::Internal)?;
        Ok(Saved {
            page: HeldText { id, text, reason },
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
    let id = tx
        .query_row(
            "DELETE FROM held_texts WHERE permission_id = ?1 RETURNING id",
            [&permission.id],
            |row| stored(row, "id"),
        )
        .optional()?;
    if let Some(id) = id {
        record(tx, permission.into(), now, &Event::HeldDiscarded { id })?;
    }
    Ok(())
}

impl Store {
    pub(crate) fn decide_held(
        &self,
        _: &Change,
        permission_id: &PermissionId,
        id: &str,
        decision: HeldDecision,
    ) -> Result<()> {
        self.0.write(|tx, now| {
            let permission = rows::load_permission(tx, permission_id)?.ok_or(Failure::Denied)?;
            if !matches!(permission.state(now), PermissionState::KeepingCurrent) {
                return Ok(());
            }
            let inputs = provenance::load(tx, permission_id)?;
            let Some(held) = load_saved(tx, permission_id)?
                .filter(|held| held.page.id == id && held.revision == inputs.revision)
            else {
                return Ok(());
            };
            tx.execute(
                "DELETE FROM held_texts WHERE permission_id = ?1",
                [permission_id],
            )?;
            let event = match decision {
                HeldDecision::Send => {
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
                        provenance::Position::Current(version),
                        crate::current::Memory::compared(&held.draft.written_from),
                    )?;
                    Event::HeldSent {
                        id: held.page.id,
                        version,
                    }
                }
                HeldDecision::Drop => {
                    let facts = super::owner::permission_facts(tx, permission_id, now)?;
                    provenance::write(
                        tx,
                        permission_id,
                        facts.standing.position(),
                        crate::current::Memory::compared(&held.draft.written_from),
                    )?;
                    Event::HeldDropped { id: held.page.id }
                }
            };
            record(tx, (&permission).into(), now, &event)?;
            Ok(())
        })
    }
}
