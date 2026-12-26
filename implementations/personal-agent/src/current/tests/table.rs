use super::*;

const STATES: [&str; 14] = [
    "current, arrived, due, notes same",
    "notes changed, current not arrived",
    "notes changed, wait not over",
    "call in flight",
    "check in flight",
    "call failed, under ten minutes",
    "call failed again after the retry",
    "held by the check",
    "held after typing or setting aside",
    "current typed",
    "version 1 from the sharing page",
    "set aside by the person",
    "set aside by the agent",
    "stopped",
];
const EVENTS: [&str; 11] = [
    "Start", "Note", "Due", "Arrived", "Send", "Drop", "Stop", "Revise", "Aside", "10 min", "Done",
];

#[derive(Clone, Copy)]
enum Expect {
    Nothing,
    Wait,
    RetryWait,
    Write,
    Publish,
    HoldUnsure,
    HoldTyped,
    HoldAside,
    HoldWithoutNote,
    HoldUnseen,
    PersonAct,
    HeldDecision,
    InFlight,
    NoCallToFinish,
    NoCurrentToReceive,
}
use Expect::*;

const CELLS: [[Expect; 11]; 14] = [
    [
        Nothing,
        Write,
        Nothing,
        Nothing,
        Nothing,
        Nothing,
        PersonAct,
        PersonAct,
        PersonAct,
        Nothing,
        NoCallToFinish,
    ],
    [
        Nothing,
        Nothing,
        Nothing,
        Write,
        Nothing,
        Nothing,
        PersonAct,
        PersonAct,
        PersonAct,
        Nothing,
        NoCallToFinish,
    ],
    [
        Wait,
        Wait,
        Write,
        Wait,
        Nothing,
        Nothing,
        PersonAct,
        PersonAct,
        PersonAct,
        Wait,
        NoCallToFinish,
    ],
    [
        Write, InFlight, InFlight, InFlight, Nothing, Nothing, PersonAct, PersonAct, PersonAct,
        InFlight, Publish,
    ],
    [
        Write, InFlight, InFlight, InFlight, Nothing, Nothing, PersonAct, PersonAct, PersonAct,
        InFlight, HoldUnsure,
    ],
    [
        Write,
        RetryWait,
        RetryWait,
        RetryWait,
        Nothing,
        Nothing,
        PersonAct,
        PersonAct,
        PersonAct,
        Write,
        NoCallToFinish,
    ],
    [
        Write,
        RetryWait,
        RetryWait,
        RetryWait,
        Nothing,
        Nothing,
        PersonAct,
        PersonAct,
        PersonAct,
        Write,
        NoCallToFinish,
    ],
    [
        Nothing,
        Nothing,
        Nothing,
        Nothing,
        HeldDecision,
        HeldDecision,
        PersonAct,
        PersonAct,
        PersonAct,
        Nothing,
        NoCallToFinish,
    ],
    [
        Nothing,
        Nothing,
        Nothing,
        Nothing,
        HeldDecision,
        HeldDecision,
        PersonAct,
        PersonAct,
        PersonAct,
        Nothing,
        NoCallToFinish,
    ],
    [
        Nothing,
        HoldTyped,
        Nothing,
        Nothing,
        Nothing,
        Nothing,
        PersonAct,
        PersonAct,
        PersonAct,
        Nothing,
        NoCallToFinish,
    ],
    [
        Nothing,
        Write,
        Nothing,
        Nothing,
        Nothing,
        Nothing,
        PersonAct,
        PersonAct,
        PersonAct,
        Nothing,
        NoCallToFinish,
    ],
    [
        Nothing,
        HoldAside,
        Nothing,
        NoCurrentToReceive,
        Nothing,
        Nothing,
        PersonAct,
        PersonAct,
        PersonAct,
        Nothing,
        NoCallToFinish,
    ],
    [
        Nothing,
        Publish,
        Nothing,
        NoCurrentToReceive,
        Nothing,
        Nothing,
        PersonAct,
        PersonAct,
        PersonAct,
        Nothing,
        NoCallToFinish,
    ],
    [
        Nothing, Nothing, Nothing, Nothing, Nothing, Nothing, Nothing, Nothing, Nothing, Nothing,
        Nothing,
    ],
];

#[test]
fn state_and_event_table() {
    let mut rows = 0;
    for (index, cells) in CELLS.iter().enumerate() {
        // State 13 and every event in it are impossible: only the person sets aside.
        if index == 12 {
            continue;
        }
        let variants: &[bool] = match index + 1 {
            // A current typed version has no citations.
            10 | 12 | 14 => &[false],
            _ => &[false, true],
        };
        let variants = variants
            .iter()
            .flat_map(|&missing| [(missing, true), (missing, false)]);
        for (missing, sends_unseen) in variants {
            for (column, &expected) in cells.iter().enumerate() {
                rows += 1;
                let expected = match expected {
                    Publish if missing => HoldWithoutNote,
                    Publish if !sends_unseen => HoldUnseen,
                    expected => expected,
                };
                let name = format!(
                    "{} {} / {} (missing note: {missing}, sends unseen: {sends_unseen})",
                    index + 1,
                    STATES[index],
                    EVENTS[column]
                );
                let mut facts = Facts::new();
                facts.sends_unseen = sends_unseen;
                let mut seconds = 60;
                match index + 1 {
                    2 => {
                        facts.add_note();
                        facts.received = 1;
                    }
                    3 => {
                        facts.add_note();
                        seconds = 59;
                    }
                    4 | 5 => {
                        facts.add_note();
                        facts.removed = index == 4;
                    }
                    6 | 7 => {
                        facts.add_note();
                        facts.failed_at = Some(origin() + TimeDelta::seconds(seconds));
                    }
                    8 | 9 => facts.held = true,
                    10 => {
                        facts.typed = true;
                        facts.cited.clear();
                    }
                    12 => facts.standing = Standing::PersonAside,
                    14 => facts.active = false,
                    _ => {}
                }
                if missing {
                    facts.cited = NoteIds::from([3]);
                    facts.removed = true;
                }
                let mut input = Event::Ready;
                match EVENTS[column] {
                    // A restart has no old model call or retry timer.
                    "Start" => facts.failed_at = None,
                    "Note" => facts.add_note(),
                    "Due" if index == 2 => seconds = 60,
                    "Arrived" if index == 1 => facts.received = 2,
                    "10 min" if facts.failed_at.is_some() => seconds += 600,
                    "Done" => input = Event::Draft("Salad.", Check::Unsure),
                    _ => {}
                }
                let at = origin() + TimeDelta::seconds(seconds);
                let expected = match expected {
                    Nothing
                        if matches!(
                            EVENTS[column],
                            "Send" | "Drop" | "Stop" | "Revise" | "Aside"
                        ) =>
                    {
                        // No held form to consume or the permission is stopped. These
                        // owner operations are outside model planning.
                        assert!(!facts.held || !facts.active, "{name}");
                        continue;
                    }
                    Nothing => Step::Nothing,
                    Wait => Step::Wait(origin() + TimeDelta::seconds(60)),
                    RetryWait => Step::Wait(origin() + TimeDelta::seconds(660)),
                    Write => Step::Write,
                    Publish | HoldUnsure | HoldTyped | HoldAside | HoldWithoutNote | HoldUnseen => {
                        let check = if matches!(expected, HoldUnsure) {
                            Check::Unsure
                        } else {
                            Check::Clear
                        };
                        input = Event::Draft("Salad.", check);
                        match expected {
                            Publish => Step::Publish,
                            HoldUnsure => Step::Hold(HoldReason::Unsure),
                            HoldTyped => Step::Hold(HoldReason::Typed),
                            HoldAside => Step::Hold(HoldReason::PersonAside),
                            HoldWithoutNote => Step::Hold(HoldReason::WithoutNote),
                            HoldUnseen => Step::Hold(HoldReason::Unseen),
                            _ => unreachable!(),
                        }
                    }
                    // The owner/store tests drive these without calling the model step.
                    PersonAct => {
                        assert!(facts.active, "{name}");
                        continue;
                    }
                    HeldDecision => {
                        assert!(facts.held, "{name}");
                        continue;
                    }
                    // There is no concurrent background caller, result, or current
                    // version respectively for these events to act on.
                    InFlight | NoCallToFinish | NoCurrentToReceive => continue,
                };
                assert_eq!(decision(&facts, at, input), expected, "{name}");
            }
        }
    }
    assert_eq!(rows, 506);
}

#[test]
fn call_and_reply_boundary_rows() {
    let at = origin() + TimeDelta::seconds(60);
    let mut facts = Facts::new();
    facts.available.clear();
    assert_eq!(
        decision(&facts, at, Event::Ready),
        Step::Nothing,
        "empty inputs keep an arrived answer"
    );
    facts.cited.clear();
    facts.written_from.clear();
    assert_eq!(
        decision(&facts, at, Event::Ready),
        Step::Nothing,
        "empty inputs with a text that used none"
    );
    facts.available.insert(1);
    assert_eq!(
        decision(&facts, at, Event::Empty),
        Step::Retry,
        "first empty reply"
    );
    facts.last_empty = Some(facts.available.clone());
    assert_eq!(
        decision(&facts, at, Event::Empty),
        Step::Remember,
        "second empty reply remembers the notes"
    );
    facts.last_empty = Some(NoteIds::from([2]));
    assert_eq!(
        decision(&facts, at, Event::Empty),
        Step::Retry,
        "empty reply with different notes"
    );
    assert_eq!(
        decision(&facts, at, Event::Draft("Soup.", Check::Pending)),
        Step::Remember,
        "same answer"
    );
    facts.cited.insert(1);
    facts.draft_cited = facts.cited.clone();
    assert_eq!(
        decision(&facts, at, Event::Draft("Salad.", Check::Pending)),
        Step::Remember,
        "same cited notes"
    );
    facts.draft_cited.clear();
    assert_eq!(
        decision(&facts, at, Event::Draft("Salad.", Check::Pending)),
        Step::Publish,
        "no citations is not a match"
    );
    facts.removed = true;
    assert_eq!(
        decision(&facts, at, Event::Draft("Salad.", Check::Pending)),
        Step::Check,
        "removed sentence requires a check"
    );
    assert_eq!(
        decision(&facts, at, Event::Draft("Salad.", Check::Clear)),
        Step::Publish,
        "clear check"
    );
    facts.typed = true;
    assert_eq!(
        decision(&facts, at, Event::Draft("Salad.", Check::Unsure)),
        Step::Hold(HoldReason::Unsure),
        "unsure before typed"
    );
    facts.standing = Standing::FirstAside;
    facts.sent = 0;
    facts.received = 0;
    facts.written_from.clone_from(&facts.available);
    assert_eq!(
        decision(&facts, at, Event::Ready),
        Step::Write,
        "first approval exception with the same notes"
    );
    facts.sent = 2;
    assert_eq!(
        decision(&facts, at - TimeDelta::seconds(1), Event::Ready),
        Step::Wait(at),
        "sent first answer starts the wait"
    );
    assert_eq!(
        decision(&facts, at, Event::Draft("Salad.", Check::Clear)),
        Step::Hold(HoldReason::PersonAside),
        "person aside before typed"
    );
}

#[test]
fn missing_note_rows() {
    let at = origin() + TimeDelta::seconds(60);
    let mut facts = Facts::new();
    facts.removed = true;
    facts.available.clear();
    facts.written_from.clear();
    assert_eq!(
        decision(&facts, at, Event::Ready),
        Step::Nothing,
        "all cited notes taken out"
    );
    facts.available.insert(2);
    for (check, expected) in [
        (Check::Pending, Step::Check),
        (Check::Unsure, Step::Hold(HoldReason::Unsure)),
        (Check::Clear, Step::Hold(HoldReason::WithoutNote)),
    ] {
        assert_eq!(
            decision(&facts, at, Event::Draft("Salad.", check)),
            expected,
            "missing note / {check:?}"
        );
    }
    assert_eq!(
        decision(&facts, at, Event::Empty),
        Step::Retry,
        "first empty with a missing note"
    );
    facts.last_empty = Some(facts.available.clone());
    assert_eq!(
        decision(&facts, at, Event::Empty),
        Step::Remember,
        "second empty with a missing note"
    );
    let outcome = settle(state(&facts), Reply::Empty, at);
    let remembered = state(&facts).memory(outcome);
    assert_eq!(remembered.compared_notes, &facts.available);
    assert!(remembered.empty_reply_notes.is_none());
    facts.typed = true;
    assert_eq!(
        decision(&facts, at, Event::Draft("Salad.", Check::Clear)),
        Step::Hold(HoldReason::Typed),
        "typed before missing note"
    );
    facts.typed = false;
    facts.available.insert(1);
    assert_eq!(
        decision(&facts, at, Event::Draft("Salad.", Check::Clear)),
        Step::Publish,
        "every cited note was sent"
    );
}
