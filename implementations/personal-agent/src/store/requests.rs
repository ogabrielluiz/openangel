use std::collections::BTreeSet;

use rusqlite::Transaction;

use crate::{current::Memory, ports::DraftNote};

use super::{
    answers::{VersionSource, publish},
    engine::Writing,
    rows::{Millis, active_for, json, load_permission, request_from_row, stored},
    *,
};

pub(crate) enum ShareOutcome {
    Shared(Return),
    /// The person kept no sentence.
    NothingKept,
    /// The page was out of date, so nothing changed.
    Changed,
}

/// An answer that the person shared in this browser, and that the company has not read yet.
pub(crate) struct Unread {
    pub(crate) id: PermissionId,
    pub(crate) back: Return,
}

/// How the next draft differs from the one on the page. One press can do both.
pub(crate) struct Redraft<'a> {
    pub(crate) put_back: Option<&'a str>,
    pub(crate) leave_out: &'a NoteIds,
}

impl Store {
    pub(crate) fn request(&self, id: &RequestId) -> Result<Request> {
        self.0.read(|conn, _| open_request(conn, id))
    }

    pub(crate) fn request_and_preview(&self, id: &RequestId) -> Result<(Request, Option<Preview>)> {
        self.0
            .read(|conn, _| Ok((open_request(conn, id)?, load_preview(conn, id)?)))
    }

    pub(crate) fn begin_preview(&self, id: &RequestId) -> Result<(Request, Preview)> {
        self.0.write(|tx, _| {
            let request = open_request(tx, id)?;
            let preview = match load_preview(tx, id)? {
                Some(preview) => preview,
                None => {
                    let inputs = provenance::inputs(tx, &NoteIds::new())?;
                    let preview = Preview::new(inputs, tx.record.last_yes(&request)?.removed);
                    save_preview(tx, id, &preview)?;
                    preview
                }
            };
            Ok((request, preview))
        })
    }

    pub(crate) fn check_request_open(&self, id: &RequestId) -> Result<()> {
        self.0.read(|conn, _| {
            let open = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM open_requests WHERE id = ?1)",
                [id],
                |row| row.get::<_, bool>(0),
            )?;
            open.then_some(()).ok_or(Failure::RequestUnavailable)
        })
    }

    /// The permission that a yes to this request replaces.
    pub(crate) fn older_permission(&self, request: &Request) -> Result<Option<Permission>> {
        self.0.read(|conn, now| Ok(active_for(conn, request, now)?))
    }

    /// `false` means that the page was out of date, so nothing changed.
    pub(crate) fn redraft(
        &self,
        _: &Change,
        id: &RequestId,
        shown: Option<&str>,
        kept: &BTreeSet<usize>,
        mode: Sharing,
        redraft: Redraft<'_>,
    ) -> Result<bool> {
        let Redraft {
            put_back,
            leave_out,
        } = redraft;
        self.0.write(|tx, _| {
            open_request(tx, id)?;
            let mut preview = load_preview(tx, id)?.ok_or(Failure::Denied)?;
            let unticked: Vec<_> = match (shown, &preview.draft) {
                (Some(shown), Some(draft)) if preview.id(id) == shown => {
                    let kept = draft.kept(kept).ok_or(Failure::Denied)?;
                    draft.excluded(&kept).collect()
                }
                (Some(_), _) => return Ok(false),
                // The page had no draft, so there was nothing to tick or untick.
                (None, _) if kept.is_empty() && leave_out.is_empty() => Vec::new(),
                (None, _) => return Err(Failure::Denied),
            };
            if !leave_out.is_subset(&preview.allowed())
                || (put_back.is_none() && leave_out.is_empty())
            {
                return Err(Failure::Denied);
            }
            if let Some(removal) = put_back {
                let before = preview.exclusions.len();
                preview.exclusions.retain(|other| other.id() != removal);
                if preview.exclusions.len() == before {
                    return Ok(true); // An earlier press put it back.
                }
            }
            preview.exclusions.extend(unticked);
            for source in provenance::notes_at(tx, leave_out)? {
                preview.exclusions.push(Exclusion {
                    text: source.text,
                    notes: [source.number].into_iter().collect(),
                });
            }
            preview.mode = mode;
            preview.restart();
            save_preview(tx, id, &preview)?;
            Ok(true)
        })
    }

    pub(crate) fn preview_sources(&self, inputs: &NoteIds) -> Result<Vec<DraftNote>> {
        self.0.read(|conn, _| provenance::notes_at(conn, inputs))
    }

    pub(crate) fn pending_inputs(&self, id: &RequestId, revision: u64) -> Result<Vec<DraftNote>> {
        self.0.read(|conn, _| {
            let preview = pending_preview(conn, id, revision)?;
            provenance::notes_at(conn, &preview.allowed())
        })
    }

    pub(crate) fn finish_preview(&self, id: &RequestId, revision: u64, draft: Draft) -> Result<()> {
        self.0.write(|tx, _| {
            let mut preview = pending_preview(tx, id, revision)?;
            preview.draft = Some(draft);
            Ok(save_preview(tx, id, &preview)?)
        })
    }

    pub(crate) fn approve_preview(
        &self,
        _: &Change,
        session: &Session,
        id: &RequestId,
        approved: &Approved<'_>,
    ) -> Result<ShareOutcome> {
        let form = approved.id();
        self.0.write(|tx, now| {
            if let Some(unread) = unread(tx, session, id, Some(&form))? {
                return Ok(ShareOutcome::Shared(unread.back));
            }
            let request = open_request(tx, id)?;
            let older = active_for(tx, &request, now)?;
            let preview = load_preview(tx, id)?.filter(|now| now.id(id) == approved.preview);
            let Some(Preview {
                draft: Some(draft),
                exclusions,
                ..
            }) = preview
            else {
                return Ok(ShareOutcome::Changed);
            };
            if older.as_ref().map(|older| older.id.as_str()) != approved.replaces {
                return Ok(ShareOutcome::Changed);
            }
            let kept = draft.kept(approved.kept).ok_or(Failure::Denied)?;
            let Some(decision) = draft.select(&kept, approved.mode, exclusions) else {
                return Ok(ShareOutcome::NothingKept);
            };
            let back = decide_request(tx, &request, decision, now)?;
            tx.execute(
                "UPDATE permissions SET approved_form = ?1, approved_in = ?2 WHERE request_id = ?3",
                params![form, session.digest(), id],
            )?;
            Ok(ShareOutcome::Shared(back))
        })
    }

    /// The answer to a request that is over, if this browser can still go back with it.
    pub(crate) fn unread(&self, session: &Session, id: &RequestId) -> Result<Option<Unread>> {
        self.0.read(|conn, _| Ok(unread(conn, session, id, None)?))
    }

    pub(crate) fn decide(&self, _: &Change, id: &RequestId, decision: Decision) -> Result<Return> {
        self.0
            .write(|tx, now| decide_request(tx, &open_request(tx, id)?, decision, now))
    }
}

fn way_back(
    conn: &Connection,
    request: &Request,
    permission: Option<PermissionId>,
) -> rusqlite::Result<Return> {
    let address = conn.query_row(
        "SELECT return_address FROM clients WHERE id = ?1",
        [&request.company.id],
        |row| stored(row, "return_address"),
    )?;
    Ok(Return {
        company: request.company.name.clone(),
        address,
        request: request.id.clone(),
        permission,
    })
}

/// Rule 2: until the company has read the answer, the browser that said yes can still go back. With
/// a `form`, only if the yes came with exactly that one, as in a double click.
fn unread(
    conn: &Connection,
    session: &Session,
    request: &RequestId,
    form: Option<&str>,
) -> rusqlite::Result<Option<Unread>> {
    let id: Option<PermissionId> = conn
        .query_row(
            "SELECT id FROM permissions WHERE request_id = ?1 AND approved_in = ?2
                 AND approved_form = IFNULL(?3, approved_form)
                 AND connection IS NULL AND revoked_at IS NULL",
            params![request, session.digest(), form],
            |row| stored(row, "id"),
        )
        .optional()?;
    let (Some(id), Some(request)) = (id, load_request(conn, request)?) else {
        return Ok(None);
    };
    let back = way_back(conn, &request, Some(id.clone()))?;
    Ok(Some(Unread { id, back }))
}

pub(super) fn insert_request(
    tx: &Transaction<'_>,
    request: &Request,
    now: Timestamp,
) -> rusqlite::Result<()> {
    tx.execute(
        "INSERT INTO requests (id, client_id, question, purpose, account,
                                   lasts_seconds, stop_within_seconds, decide_by)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            request.id,
            request.company.id,
            request.details.question,
            request.details.purpose,
            request.details.account,
            request.details.terms.lasts,
            request.details.terms.stop_within,
            Millis(request.decide_by),
        ],
    )?;
    record(
        tx,
        request.subject(None),
        now,
        &Event::Requested {
            details: request.details.clone(),
            decide_by: request.decide_by,
        },
    )?;
    Ok(())
}

fn decide_request(
    tx: &Writing<'_>,
    request: &Request,
    decision: Decision,
    now: Timestamp,
) -> Result<Return> {
    let permission = match decision {
        Decision::Share {
            text,
            sharing,
            source,
        } => {
            let permission = PermissionId::generated(tx.ids.opaque());
            let last = tx.record.last_yes(request)?;
            let (removed, written_from, cited, typed) = match source {
                Approval::Draft {
                    removed,
                    written_from,
                    cited,
                } => (removed, written_from, cited, false),
                Approval::Typed => {
                    let written_from = provenance::inputs(tx, &taken_out(&last.removed))?;
                    (last.removed, written_from, NoteIds::new(), true)
                }
            };
            let ask_by = sharing.ask_by(now, request.details.terms.lasts);
            settle_others(tx, request, &removed, now)?;
            replace_older(tx, request, &permission, now)?;
            tx.record
                .shared(request, &permission, &removed, &last.refused)?;
            tx.execute(
                "INSERT INTO permissions (id, ask_by, sends_unseen, request_id, refused)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    permission,
                    ask_by.map(Millis),
                    sharing.sends_unseen(),
                    request.id,
                    provenance::encode_refused(&last.refused),
                ],
            )?;
            record(
                tx,
                request.subject(Some(&permission)),
                now,
                &Event::Shared { mode: sharing },
            )?;
            let source = if typed {
                VersionSource::Typed
            } else {
                VersionSource::Approved(&cited)
            };
            let memory = Memory::compared(&written_from);
            publish(tx, request, &permission, text, now, source, memory)?;
            tx.execute("DELETE FROM drafts WHERE request_id = ?1", [&request.id])?;
            for (position, sentence) in removed.iter().enumerate() {
                tx.execute(
                    "INSERT INTO removed_sentences (permission_id, position, text, notes) VALUES (?1, ?2, ?3, ?4)",
                    params![permission, position as i64, sentence.as_str(), provenance::encode(&sentence.notes)],
                )?;
            }
            Some(permission)
        }
        Decision::DoNotShare => {
            close_without_sharing(tx, request, now, Event::NotShared)?;
            None
        }
    };
    Ok(way_back(tx, request, permission)?)
}

/// Rule 5: what a yes does to the other open requests for the same question. The company gave up
/// the earlier ones when it asked again. What the person removed stays out of the later ones.
fn settle_others(
    tx: &Writing<'_>,
    request: &Request,
    removed: &[Exclusion],
    now: Timestamp,
) -> rusqlite::Result<()> {
    let topic = request.topic();
    let open = open_requests(tx)?.into_iter();
    let mut same = open.filter(|open| open.topic() == topic);
    for earlier in same.by_ref().take_while(|open| open.id != request.id) {
        let by = request.id.clone();
        close_without_sharing(tx, &earlier, now, Event::RequestReplaced { by })?;
    }
    for later in same {
        carry_removals(tx, &later.id, removed)?;
    }
    Ok(())
}

/// Rule 5: one yes ends the older permission for the same question, also one that the store lost.
fn replace_older(
    tx: &Writing<'_>,
    request: &Request,
    new: &PermissionId,
    now: Timestamp,
) -> rusqlite::Result<()> {
    for id in tx.record.not_revoked(request)? {
        let older = load_permission(tx, &id)?;
        if older
            .as_ref()
            .is_some_and(|older| older.status(now) != Status::Active)
        {
            continue; // It ran out before this yes.
        }
        let revocation = Revocation {
            at: now,
            replaced_by: Some(new.clone()),
        };
        match older {
            Some(older) => answers::revoke(tx, &older, revocation)?,
            None => answers::revoke_lost(tx, &id, revocation)?,
        }
    }
    Ok(())
}

/// Rule 5: what the person removed from the last answer that they shared stays out of the draft of
/// an open request for the same question.
pub(super) fn carry_removals(
    conn: &Connection,
    open: &RequestId,
    removed: &[Exclusion],
) -> rusqlite::Result<()> {
    let Some(mut preview) = load_preview(conn, open)? else {
        return Ok(());
    };
    let mut missing = removed.to_vec();
    missing.retain(|removal| !preview.exclusions.contains(removal));
    if missing.is_empty() {
        return Ok(());
    }
    preview.exclusions.extend(missing);
    preview.restart();
    save_preview(conn, open, &preview)
}

fn close_without_sharing(
    tx: &Writing<'_>,
    request: &Request,
    at: Timestamp,
    event: Event,
) -> rusqlite::Result<()> {
    tx.record.not_shared(&request.id)?;
    end_request(tx, request.subject(None), at, event)
}

pub(super) fn end_request(
    tx: &Transaction<'_>,
    subject: Subject<'_>,
    at: Timestamp,
    event: Event,
) -> rusqlite::Result<()> {
    let id = subject.request;
    record(tx, subject, at, &event)?;
    tx.execute("DELETE FROM requests WHERE id = ?1", [id])?;
    Ok(())
}

fn save_preview(conn: &Connection, id: &RequestId, preview: &Preview) -> rusqlite::Result<()> {
    let saved = serde_json::to_string(preview).expect("preview serializes");
    conn.execute(
        "INSERT INTO drafts (request_id, draft) VALUES (?1, ?2)
         ON CONFLICT(request_id) DO UPDATE SET draft = excluded.draft",
        params![id, saved],
    )?;
    Ok(())
}

fn pending_preview(conn: &Connection, id: &RequestId, revision: u64) -> Result<Preview> {
    open_request(conn, id)?;
    load_preview(conn, id)?
        .filter(|preview| preview.draft.is_none() && preview.revision == revision)
        .ok_or(Failure::Denied)
}

fn load_preview(conn: &Connection, id: &RequestId) -> rusqlite::Result<Option<Preview>> {
    conn.query_row(
        "SELECT draft FROM drafts WHERE request_id = ?1",
        [id],
        |row| json(row, "draft"),
    )
    .optional()
}

impl Request {
    pub(super) fn subject<'a>(&'a self, permission: Option<&'a PermissionId>) -> Subject<'a> {
        Subject {
            client: &self.company.id,
            request: &self.id,
            permission,
        }
    }
}

pub(super) fn open_request(conn: &Connection, id: &RequestId) -> Result<Request> {
    conn.query_row(
        "SELECT r.*, c.name AS client_name FROM open_requests r
         JOIN clients c ON c.id = r.client_id WHERE r.id = ?1",
        [id],
        request_from_row,
    )
    .optional()?
    .ok_or(Failure::RequestUnavailable)
}

/// The open requests, in the order in which they came.
pub(super) fn open_requests(conn: &Connection) -> rusqlite::Result<Vec<Request>> {
    conn.prepare(
        "SELECT r.*, c.name AS client_name FROM requests r
         JOIN open_requests o ON o.id = r.id
         JOIN clients c ON c.id = r.client_id ORDER BY r.rowid",
    )?
    .query_map([], request_from_row)?
    .collect()
}

pub(super) fn load_request(conn: &Connection, id: &RequestId) -> rusqlite::Result<Option<Request>> {
    conn.query_row(
        "SELECT r.*, c.name AS client_name FROM requests r
         JOIN clients c ON c.id = r.client_id WHERE r.id = ?1",
        [id],
        request_from_row,
    )
    .optional()
}
