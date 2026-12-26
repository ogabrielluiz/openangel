use super::{owner::permission_facts, provenance::Position, *};
use crate::{
    current::{self, Check, FailedCall, Plan, Reply, Settlement},
    ports::DraftNote,
};

pub(crate) struct Candidate {
    pub(crate) facts: PermissionFacts,
    pub(crate) notes: Vec<DraftNote>,
    available: NoteIds,
}

impl Candidate {
    pub(crate) fn revision(&self) -> i64 {
        self.facts.saved.revision
    }

    fn state<'a>(
        &'a self,
        facts: &'a PermissionFacts,
        failed_call: Option<FailedCall>,
    ) -> current::State<'a> {
        let standing = match &facts.standing {
            Standing::Answer { version, cited } => current::Standing::Answer {
                version: version.version,
                text: version.text.as_str(),
                cited,
            },
            Standing::Aside { .. } => current::Standing::PersonAside {
                before_receipt: facts.saved.aside_before_receipt,
            },
        };
        current::State {
            standing,
            connection: facts.permission.connection,
            highest_sent: facts.permission.highest_sent,
            latest_effective_at: facts.latest_effective_at,
            lasts: facts.permission.request.details.terms.lasts.duration(),
            last_asked: facts.last_asked,
            sends_unseen: facts.permission.sends_unseen,
            revision: facts.saved.revision,
            failed_call,
            typed: facts.saved.typed,
            removed: !facts.removed.is_empty(),
            compared_notes: &facts.saved.compared_notes,
            refused: &facts.saved.refused,
            available: &self.available,
            last_empty: facts.saved.empty_reply_notes.as_ref(),
        }
    }

    fn plan_for(&self, facts: &PermissionFacts, failed_call: Option<FailedCall>) -> Plan {
        if !facts.eligible() {
            return Plan::Nothing;
        }
        current::plan(self.state(facts, failed_call), facts.now)
    }

    pub(crate) fn plan(&self, failed_call: Option<FailedCall>) -> Plan {
        self.plan_for(&self.facts, failed_call)
    }

    pub(crate) fn settle(&self, attempt: Attempt<'_>, at: Timestamp) -> Settlement {
        attempt.settle(self.state(&self.facts, None), at)
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Attempt<'a> {
    Failed,
    Empty,
    Draft {
        draft: &'a Draft,
        text: &'a AnswerText,
        check: Check,
    },
}

impl Attempt<'_> {
    fn settle(self, state: current::State<'_>, at: Timestamp) -> Settlement {
        match self {
            Self::Failed => current::settle(state, Reply::Failed, at),
            Self::Empty => current::settle(state, Reply::Empty, at),
            Self::Draft { draft, text, check } => current::settle(
                state,
                Reply::Draft {
                    text: text.as_str(),
                    cited: &draft.cited(),
                    check,
                },
                at,
            ),
        }
    }
}

impl Store {
    pub(crate) fn refresh_ids(&self) -> Result<Vec<PermissionId>> {
        self.0.read(|conn, _| {
            Ok(conn.prepare(
                "SELECT id FROM permissions WHERE ask_by IS NULL AND revoked_at IS NULL ORDER BY rowid",
            )?.query_map([], |row| rows::stored(row, "id"))?.collect::<rusqlite::Result<_>>()?)
        })
    }

    pub(crate) fn refresh_clock(&self) -> &dyn Clock {
        self.0.clock()
    }

    pub(crate) fn candidate(&self, id: &PermissionId) -> Result<Candidate> {
        self.0.read(|conn, now| {
            let facts = permission_facts(conn, id, now)?;
            if !facts.eligible() {
                return Err(Failure::Denied);
            }
            let excluded = taken_out(&facts.removed);
            let none = NoteIds::new();
            let cited = match &facts.standing {
                Standing::Answer { cited, .. } => cited,
                Standing::Aside { .. } => &none,
            };
            let notes = provenance::draft_notes(conn, &excluded, cited)?;
            let available = notes.iter().map(|note| note.number).collect();
            Ok(Candidate {
                facts,
                notes,
                available,
            })
        })
    }

    pub(crate) fn check_still_due(
        &self,
        work: &Candidate,
        failed_call: Option<FailedCall>,
        attempt: Attempt<'_>,
        settled_at: Timestamp,
    ) -> Result<bool> {
        self.0.read(|conn, now| {
            Ok(recheck_call(
                conn,
                now,
                work,
                failed_call,
                attempt,
                settled_at,
                Settlement::Check,
            )?
            .is_some())
        })
    }

    pub(crate) fn finish_call(
        &self,
        work: &Candidate,
        failed_call: Option<FailedCall>,
        attempt: Attempt<'_>,
        settled_at: Timestamp,
        expected: Settlement,
    ) -> Result<()> {
        self.0.write(|tx, now| {
            let Some(facts) =
                recheck_call(tx, now, work, failed_call, attempt, settled_at, expected)?
            else {
                return Ok(());
            };
            let id = &facts.permission.id;
            let memory = work.state(&facts, failed_call).memory(expected);
            let mut position = facts.standing.position();
            match (expected, attempt) {
                (Settlement::Check, _) => return Ok(()),
                (Settlement::Hold(reason), Attempt::Draft { draft, .. }) => {
                    let text_id = format!("h_{}", self.0.ids.opaque());
                    held::hold(tx, &facts, text_id, draft, reason, now)?;
                }
                (Settlement::Publish, Attempt::Draft { draft, text, .. }) => {
                    let version = answers::next_version(tx, id)?;
                    answers::append_version(
                        tx,
                        &facts.permission.request,
                        id,
                        version,
                        text.clone(),
                        now,
                        answers::VersionSource::Agent(&draft.cited()),
                    )?;
                    position = Position::Current(version);
                }
                (Settlement::Remember | Settlement::Retry { .. }, _) => {}
                (Settlement::Hold(_) | Settlement::Publish, _) => return Err(Failure::Internal),
            }
            provenance::write(tx, id, position, memory)?;
            Ok(())
        })
    }
}

fn recheck_call(
    conn: &Connection,
    now: Timestamp,
    work: &Candidate,
    failed_call: Option<FailedCall>,
    attempt: Attempt<'_>,
    settled_at: Timestamp,
    expected: Settlement,
) -> Result<Option<PermissionFacts>> {
    let facts = match permission_facts(conn, &work.facts.permission.id, now) {
        Ok(facts) => facts,
        Err(Failure::Denied) => return Ok(None),
        Err(error) => return Err(error),
    };
    if work.plan_for(&facts, failed_call) != Plan::Write {
        return Ok(None);
    }
    // New notes can wake later work. This attempt is evaluated with the notes it used.
    let state = work.state(&facts, failed_call);
    Ok(
        (attempt.settle(state, settled_at) == expected && facts.saved.revision == work.revision())
            .then_some(facts),
    )
}
