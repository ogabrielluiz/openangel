use std::collections::BTreeSet;

use rusqlite::Transaction;
use serde::Deserialize;
use url::Url;

use crate::{current::Memory, ports::DraftNote};

use super::{
    answers::{VersionSource, publish},
    engine::Writing,
    rows::{Millis, request_from_row, stored},
    *,
};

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
                    let preview = Preview {
                        revision: 0,
                        inputs: provenance::inputs(tx, &NoteIds::new())?,
                        exclusions: Vec::new(),
                        mode: Sharing::ShareOnce,
                        draft: None,
                    };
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

    pub(crate) fn redraft(
        &self,
        _: &Change,
        id: &RequestId,
        shown: &str,
        excluded: &NoteIds,
        kept: &BTreeSet<usize>,
        mode: Sharing,
    ) -> Result<()> {
        self.0.write(|tx, _| {
            open_request(tx, id)?;
            let mut preview = shown_preview(tx, id, shown)?;
            if excluded.is_empty() || !excluded.is_subset(&preview.allowed()) {
                return Err(Failure::Denied);
            }
            let draft = preview.draft.take().ok_or(Failure::Denied)?;
            let kept = draft.kept(kept).ok_or(Failure::Denied)?;
            preview.exclusions.extend(draft.excluded(&kept));
            for source in provenance::notes_at(tx, excluded)? {
                preview.exclusions.push(Exclusion {
                    text: source.text,
                    notes: [source.number].into_iter().collect(),
                });
            }
            preview.revision = preview.revision.checked_add(1).ok_or(Failure::Internal)?;
            preview.mode = mode;
            preview.draft = preview.allowed().is_empty().then(Draft::empty);
            save_preview(tx, id, &preview)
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
            save_preview(tx, id, &preview)
        })
    }

    pub(crate) fn approve_preview(
        &self,
        _: &Change,
        id: &RequestId,
        shown: &str,
        indices: &BTreeSet<usize>,
        mode: Sharing,
    ) -> Result<Option<Url>> {
        self.0.write(|tx, now| {
            let request = open_request(tx, id)?;
            let preview = shown_preview(tx, id, shown)?;
            let draft = preview.draft.ok_or(Failure::Denied)?;
            let kept = draft.kept(indices).ok_or(Failure::Denied)?;
            let decision = draft.select(&kept, mode, preview.exclusions);
            decision
                .map(|decision| self.decide_open(tx, &request, decision, now))
                .transpose()
        })
    }

    pub(crate) fn decide(&self, _: &Change, id: &RequestId, decision: Decision) -> Result<Url> {
        self.0
            .write(|tx, now| self.decide_open(tx, &open_request(tx, id)?, decision, now))
    }

    fn decide_open(
        &self,
        tx: &Writing<'_>,
        request: &Request,
        decision: Decision,
        now: Timestamp,
    ) -> Result<Url> {
        let address: ReturnAddress = tx.query_row(
            "SELECT return_address FROM clients WHERE id = ?1",
            [&request.company.id],
            |row| stored(row, "return_address"),
        )?;
        let permission = decide_request(tx, request, decision, now)?;
        Ok(address.destination(&request.id, permission.as_ref()))
    }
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
) -> Result<Option<PermissionId>> {
    match decision {
        Decision::Share {
            text,
            sharing,
            source,
        } => {
            let permission = PermissionId::generated(tx.ids.opaque());
            let (removed, written_from, cited, typed) = match source {
                Approval::Draft {
                    removed,
                    written_from,
                    cited,
                } => (removed, written_from, cited, false),
                Approval::Typed => (
                    Vec::new(),
                    provenance::inputs(tx, &NoteIds::new())?,
                    NoteIds::new(),
                    true,
                ),
            };
            let ask_by = sharing.ask_by(now, request.details.terms.lasts);
            tx.record.shared(request, &permission)?;
            tx.execute(
                "INSERT INTO permissions (id, ask_by, sends_unseen, request_id)
                 VALUES (?1, ?2, ?3, ?4)",
                params![
                    permission,
                    ask_by.map(Millis),
                    sharing.sends_unseen(),
                    request.id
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
            Ok(Some(permission))
        }
        Decision::DoNotShare => {
            tx.record.not_shared(&request.id)?;
            end_request(tx, request.subject(None), now, Event::NotShared)?;
            Ok(None)
        }
    }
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

fn save_preview(conn: &Connection, id: &RequestId, preview: &Preview) -> Result<()> {
    let saved = serde_json::to_string(preview).expect("preview serializes");
    conn.execute(
        "INSERT INTO drafts (request_id, draft) VALUES (?1, ?2)
         ON CONFLICT(request_id) DO UPDATE SET draft = excluded.draft",
        params![id, saved],
    )?;
    Ok(())
}

fn shown_preview(conn: &Connection, id: &RequestId, shown: &str) -> Result<Preview> {
    load_preview(conn, id)?
        .filter(|preview| preview.draft.is_some() && preview.id(id) == shown)
        .ok_or(Failure::Denied)
}

fn pending_preview(conn: &Connection, id: &RequestId, revision: u64) -> Result<Preview> {
    open_request(conn, id)?;
    load_preview(conn, id)?
        .filter(|preview| preview.draft.is_none() && preview.revision == revision)
        .ok_or(Failure::Denied)
}

fn load_preview(conn: &Connection, id: &RequestId) -> Result<Option<Preview>> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Saved {
        Preview(Preview),
        Draft(Draft),
    }
    let raw: Option<String> = conn
        .query_row(
            "SELECT draft FROM drafts WHERE request_id = ?1",
            [id],
            |row| stored(row, "draft"),
        )
        .optional()?;
    raw.map(|raw| {
        let saved = serde_json::from_str(&raw).map_err(|_| Failure::Internal)?;
        Ok(match saved {
            Saved::Preview(preview) => preview,
            Saved::Draft(draft) => Preview {
                revision: 0,
                inputs: draft.written_from.clone(),
                exclusions: Vec::new(),
                mode: Sharing::ShareOnce,
                draft: Some(draft),
            },
        })
    })
    .transpose()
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

pub(super) fn open_requests(conn: &Connection) -> rusqlite::Result<Vec<Request>> {
    conn.prepare(
        "SELECT r.*, c.name AS client_name FROM open_requests r
         JOIN clients c ON c.id = r.client_id",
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
