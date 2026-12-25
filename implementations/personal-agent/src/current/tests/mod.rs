use chrono::TimeDelta;

use super::*;

mod asking;
mod newer_notes;
mod retry;
mod table;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Standing {
    Answer,
    PersonAside,
    FirstAside,
}

struct Facts {
    standing: Standing,
    active: bool,
    held: bool,
    typed: bool,
    removed: bool,
    sends_unseen: bool,
    asked_at: Option<Timestamp>,
    sent: u32,
    received: u32,
    effective_at: Timestamp,
    failed_at: Option<Timestamp>,
    revision: i64,
    failed_revision: i64,
    written_from: NoteIds,
    refused: RefusedTexts,
    cited: NoteIds,
    available: NoteIds,
    last_empty: Option<NoteIds>,
    draft_cited: NoteIds,
}

impl Facts {
    fn new() -> Self {
        Self {
            standing: Standing::Answer,
            active: true,
            held: false,
            typed: false,
            removed: false,
            sends_unseen: true,
            asked_at: None,
            sent: 2,
            received: 2,
            effective_at: origin(),
            failed_at: None,
            revision: 1,
            failed_revision: 1,
            written_from: NoteIds::from([1]),
            refused: RefusedTexts::new(),
            cited: NoteIds::from([1]),
            available: NoteIds::from([1]),
            last_empty: None,
            draft_cited: NoteIds::from([2]),
        }
    }

    fn add_note(&mut self) {
        self.available.insert(2);
    }
}

#[derive(Clone, Copy)]
enum Event {
    Ready,
    Empty,
    Draft(&'static str, Check),
}

fn origin() -> Timestamp {
    "2026-11-29T12:00:00Z".parse().unwrap()
}

#[derive(Debug, PartialEq, Eq)]
enum Step {
    Nothing,
    Wait(Timestamp),
    Write,
    Retry,
    Remember,
    Check,
    Hold(HoldReason),
    Publish,
}

fn decision(facts: &Facts, at: Timestamp, event: Event) -> Step {
    let permission = if facts.active {
        PermissionState::KeepingCurrent
    } else {
        PermissionState::Stopped(at)
    };
    if !eligible(permission, facts.held) {
        return Step::Nothing;
    }
    let state = state(facts);
    match super::plan(state, at) {
        Plan::Nothing => return Step::Nothing,
        Plan::Wait(at) => return Step::Wait(at),
        Plan::Write => {}
    }
    let reply = match event {
        Event::Ready => return Step::Write,
        Event::Empty => Reply::Empty,
        Event::Draft(text, check) => Reply::Draft {
            text,
            cited: &facts.draft_cited,
            check,
        },
    };
    match settle(state, reply, at) {
        Settlement::Retry { .. } => Step::Retry,
        Settlement::Remember => Step::Remember,
        Settlement::Check => Step::Check,
        Settlement::Hold(reason) => Step::Hold(reason),
        Settlement::Publish => Step::Publish,
    }
}

fn state(facts: &Facts) -> State<'_> {
    State {
        standing: match facts.standing {
            Standing::Answer => super::Standing::Answer {
                version: VersionNumber(2),
                text: "Soup.",
                cited: &facts.cited,
            },
            Standing::PersonAside | Standing::FirstAside => super::Standing::PersonAside {
                before_receipt: facts.standing == Standing::FirstAside,
            },
        },
        highest_sent: VersionNumber(facts.sent),
        connection: if facts.sent == 0 {
            ConnectionState::AwaitingFirstRead
        } else {
            ConnectionState::Connected {
                highest_received: VersionNumber(facts.received),
            }
        },
        latest_effective_at: facts.effective_at,
        lasts: TimeDelta::seconds(60),
        last_asked: facts.asked_at,
        sends_unseen: facts.sends_unseen,
        revision: facts.revision,
        failed_call: facts.failed_at.map(|at| FailedCall {
            revision: facts.failed_revision,
            at,
        }),
        typed: facts.typed,
        removed: facts.removed,
        compared_notes: &facts.written_from,
        refused: &facts.refused,
        available: &facts.available,
        last_empty: facts.last_empty.as_ref(),
    }
}

#[test]
fn step_enforces_receipt_wait_and_consent() {
    let now = origin() + TimeDelta::seconds(60);
    let before = now - TimeDelta::seconds(1);
    let mut facts = Facts::new();
    facts.received = 0;
    facts.add_note();
    facts.removed = true;
    let draft = |check| Event::Draft("Salad.", check);
    assert_eq!(decision(&facts, before, Event::Ready), Step::Nothing);
    facts.received = 2;
    assert_eq!(decision(&facts, before, Event::Ready), Step::Wait(now));
    assert_eq!(decision(&facts, now, Event::Ready), Step::Write);
    assert_eq!(decision(&facts, now, draft(Check::Pending)), Step::Check);
    assert_eq!(
        decision(&facts, now, draft(Check::Unsure)),
        Step::Hold(HoldReason::Unsure)
    );
    assert_eq!(decision(&facts, now, draft(Check::Clear)), Step::Publish);
    facts.sends_unseen = false;
    assert_eq!(
        decision(&facts, now, draft(Check::Clear)),
        Step::Hold(HoldReason::Unseen)
    );
    facts.typed = true;
    assert_eq!(
        decision(&facts, now, draft(Check::Clear)),
        Step::Hold(HoldReason::Typed)
    );
    facts.held = true;
    assert_eq!(decision(&facts, now, draft(Check::Clear)), Step::Nothing);
}
