use chrono::TimeDelta;

use crate::domain::{
    ConnectionState, HoldReason, NoteIds, PermissionState, RefusedTexts, Timestamp, VersionNumber,
};

#[derive(Clone, Copy)]
pub(crate) enum Standing<'a> {
    Answer {
        version: VersionNumber,
        text: &'a str,
        cited: &'a NoteIds,
    },
    PersonAside {
        before_receipt: bool,
    },
}

#[derive(Clone, Copy)]
pub(crate) struct FailedCall {
    pub(crate) revision: i64,
    pub(crate) at: Timestamp,
}

#[derive(Clone, Copy)]
pub(crate) struct State<'a> {
    pub(crate) standing: Standing<'a>,
    pub(crate) connection: ConnectionState,
    pub(crate) highest_sent: VersionNumber,
    pub(crate) latest_effective_at: Timestamp,
    pub(crate) lasts: TimeDelta,
    pub(crate) last_asked: Option<Timestamp>,
    pub(crate) sends_unseen: bool,
    pub(crate) revision: i64,
    pub(crate) failed_call: Option<FailedCall>,
    pub(crate) typed: bool,
    pub(crate) removed: bool,
    pub(crate) compared_notes: &'a NoteIds,
    pub(crate) refused: &'a RefusedTexts,
    pub(crate) available: &'a NoteIds,
    pub(crate) last_empty: Option<&'a NoteIds>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Check {
    Pending,
    Clear,
    Unsure,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Plan {
    Nothing,
    Wait(Timestamp),
    Write,
}

#[derive(Clone, Copy)]
pub(crate) enum Reply<'a> {
    Failed,
    Empty,
    Draft {
        text: &'a str,
        cited: &'a NoteIds,
        check: Check,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Settlement {
    Retry { empty: bool, at: Timestamp },
    Remember,
    Check,
    Hold(HoldReason),
    Publish,
}

fn retry_at(failed_at: Timestamp) -> Timestamp {
    failed_at + TimeDelta::minutes(10)
}

// A failed store scan pauses before trying to load the permissions again.
pub(crate) fn store_retry_at(now: Timestamp) -> Timestamp {
    retry_at(now)
}

fn highest_received(connection: ConnectionState) -> VersionNumber {
    match connection {
        ConnectionState::AwaitingFirstRead => VersionNumber::ZERO,
        ConnectionState::Connected { highest_received } => highest_received,
    }
}

pub(crate) fn eligible(permission: PermissionState, held: bool) -> bool {
    matches!(permission, PermissionState::KeepingCurrent) && !held
}

pub(crate) fn aside_before_receipt(
    already_waiting: bool,
    had_answer: bool,
    connection: ConnectionState,
) -> bool {
    already_waiting || (had_answer && highest_received(connection) == VersionNumber::ZERO)
}

pub(crate) fn arrived(connection: ConnectionState, version: VersionNumber) -> bool {
    highest_received(connection) == version
}

impl State<'_> {
    fn first_approval_needed(self) -> bool {
        // Rule 3: the person set the answer aside before any approval arrived.
        matches!(
            self.standing,
            Standing::PersonAside {
                before_receipt: true
            }
        ) && highest_received(self.connection) == VersionNumber::ZERO
    }

    // Rules 10 and 14: these texts wait for the person whatever they say.
    // Rule 12 also makes the agent ask, but only after it has a text.
    fn next_text_asks(self) -> bool {
        let set_aside = matches!(self.standing, Standing::PersonAside { .. });
        !self.first_approval_needed() && (set_aside || !self.sends_unseen)
    }

    fn due(self, now: Timestamp) -> Timestamp {
        // Rules 3 and 10: a sent first version can start the wait before receipt.
        let wait_from_latest = matches!(self.standing, Standing::Answer { .. })
            || (self.first_approval_needed() && self.highest_sent != VersionNumber::ZERO);
        let due = if wait_from_latest {
            self.latest_effective_at + self.lasts
        } else {
            now
        };
        // Rule 10: the agent asks at most once in each period.
        self.last_asked
            .filter(|_| self.next_text_asks())
            .map_or(due, |asked| due.max(asked + self.lasts))
    }
}

pub(crate) fn plan(state: State<'_>, now: Timestamp) -> Plan {
    // Rule 11: an answer still in use must arrive before background work.
    let waiting_for_receipt = matches!(state.standing, Standing::Answer { version, .. }
        if !arrived(state.connection, version));
    if waiting_for_receipt {
        return Plan::Nothing;
    }
    // Rule 10: the person refused a text that was written from the same notes.
    if state.refused.values().max() >= state.available.last() {
        return Plan::Nothing;
    }
    // Rule 11, with the first approval exception in rule 3.
    let has_newer_note = state.available.last() > state.compared_notes.last();
    if !has_newer_note && !state.first_approval_needed() {
        return Plan::Nothing;
    }
    let no_notes_to_send = state.available.is_empty();
    if no_notes_to_send {
        return Plan::Nothing;
    }
    let due = state.due(now);
    let due = state
        .failed_call
        .filter(|failed| failed.revision == state.revision)
        .map_or(due, |failed| due.max(retry_at(failed.at)));
    if now < due {
        Plan::Wait(due)
    } else {
        Plan::Write
    }
}

pub(crate) fn settle(state: State<'_>, reply: Reply<'_>, now: Timestamp) -> Settlement {
    let (text, cited, check) = match reply {
        Reply::Failed => {
            return Settlement::Retry {
                empty: false,
                at: retry_at(now),
            };
        }
        Reply::Empty => {
            let second_empty_from_same_notes = state.last_empty == Some(state.available);
            return if second_empty_from_same_notes {
                Settlement::Remember
            } else {
                Settlement::Retry {
                    empty: true,
                    at: retry_at(now),
                }
            };
        }
        Reply::Draft { text, cited, check } => (text, cited, check),
    };
    // Rule 11: the same text or the same nonempty citations leave the answer in place.
    let same_text =
        matches!(state.standing, Standing::Answer { text: current, .. } if current == text);
    let same_citations = matches!(state.standing, Standing::Answer { cited: prior, .. }
        if !cited.is_empty() && prior == cited);
    // Rule 10: the person already refused this text, whatever the reason for asking was.
    if same_text || same_citations || state.refused.contains_key(text) {
        return Settlement::Remember;
    }
    // Rules 6 and 12: the check takes precedence over the other hold reasons.
    if state.removed {
        match check {
            Check::Pending => return Settlement::Check,
            Check::Unsure => return Settlement::Hold(HoldReason::Unsure),
            Check::Clear => {}
        }
    }
    let person_set_aside = matches!(state.standing, Standing::PersonAside { .. });
    if person_set_aside {
        return Settlement::Hold(HoldReason::PersonAside);
    }
    if state.typed {
        return Settlement::Hold(HoldReason::Typed);
    }
    // Rule 12: the agent cannot carry forward an edit without the notes it rests on.
    let missing_a_cited_note = matches!(state.standing, Standing::Answer { cited, .. }
        if !cited.is_subset(state.available));
    if missing_a_cited_note {
        return Settlement::Hold(HoldReason::WithoutNote);
    }
    // Rule 10: the person sees each text first, unless they chose otherwise.
    if !state.sends_unseen {
        return Settlement::Hold(HoldReason::Unseen);
    }
    Settlement::Publish
}

// Notes compared since the last version can advance without a text taking effect.
pub(crate) struct Memory<'a> {
    pub(crate) compared_notes: &'a NoteIds,
    pub(crate) empty_reply_notes: Option<&'a NoteIds>,
    pub(crate) aside_before_receipt: bool,
    pub(crate) advance_revision: bool,
}

impl<'a> Memory<'a> {
    pub(crate) fn compared(notes: &'a NoteIds) -> Self {
        Self {
            compared_notes: notes,
            empty_reply_notes: None,
            aside_before_receipt: false,
            advance_revision: true,
        }
    }
}

impl<'a> State<'a> {
    pub(crate) fn memory(self, outcome: Settlement) -> Memory<'a> {
        match outcome {
            Settlement::Remember | Settlement::Publish => Memory::compared(self.available),
            Settlement::Retry { empty, .. } => Memory {
                compared_notes: self.compared_notes,
                empty_reply_notes: empty.then_some(self.available),
                aside_before_receipt: matches!(
                    self.standing,
                    Standing::PersonAside {
                        before_receipt: true
                    }
                ),
                advance_revision: false,
            },
            Settlement::Hold(_) | Settlement::Check => Memory {
                compared_notes: self.compared_notes,
                empty_reply_notes: None,
                aside_before_receipt: false,
                advance_revision: false,
            },
        }
    }
}

mod verdicts;
pub(crate) use verdicts::judge;

#[cfg(test)]
#[path = "current/tests/mod.rs"]
mod contract_tests;
