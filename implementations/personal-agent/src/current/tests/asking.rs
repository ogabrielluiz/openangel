use super::*;

#[test]
fn the_agent_asks_at_most_once_in_a_period() {
    let now = origin() + TimeDelta::minutes(10);
    let asked = |seconds| Some(now - TimeDelta::seconds(seconds));
    let wait = |seconds| Step::Wait(now + TimeDelta::seconds(seconds));
    for (name, standing, sends_unseen, asked_at, expected) in [
        ("never asked", Standing::Answer, false, None, Step::Write),
        (
            "asked just now",
            Standing::Answer,
            false,
            asked(0),
            wait(60),
        ),
        (
            "a second early",
            Standing::Answer,
            false,
            asked(59),
            wait(1),
        ),
        (
            "a period ago",
            Standing::Answer,
            false,
            asked(60),
            Step::Write,
        ),
        (
            "rule 14 asks whatever the person chose",
            Standing::PersonAside,
            true,
            asked(59),
            wait(1),
        ),
        (
            "rule 14 a period later",
            Standing::PersonAside,
            false,
            asked(60),
            Step::Write,
        ),
        (
            "only rule 12 can ask here",
            Standing::Answer,
            true,
            asked(0),
            Step::Write,
        ),
        (
            "rule 3 asks without this wait",
            Standing::FirstAside,
            false,
            asked(0),
            Step::Write,
        ),
    ] {
        let mut facts = Facts::new();
        facts.add_note();
        facts.standing = standing;
        facts.sends_unseen = sends_unseen;
        facts.asked_at = asked_at;
        if standing == Standing::FirstAside {
            facts.received = 0;
        }
        assert_eq!(decision(&facts, now, Event::Ready), expected, "{name}");
    }
}

#[test]
fn an_earlier_ask_does_not_bring_the_next_text_forward() {
    let mut facts = Facts::new();
    facts.add_note();
    facts.sends_unseen = false;
    facts.asked_at = Some(origin() - TimeDelta::seconds(30));
    let due = origin() + TimeDelta::seconds(60);
    assert_eq!(
        decision(&facts, origin() + TimeDelta::seconds(40), Event::Ready),
        Step::Wait(due)
    );
    assert_eq!(decision(&facts, due, Event::Ready), Step::Write);
}

#[test]
fn a_text_that_the_person_refused_neither_goes_out_nor_waits_again() {
    let now = origin() + TimeDelta::seconds(60);
    for standing in [
        Standing::Answer,
        Standing::PersonAside,
        Standing::FirstAside,
    ] {
        for bits in 0..8 {
            let mut facts = Facts::new();
            facts.add_note();
            facts.standing = standing;
            facts.typed = bits & 1 != 0;
            facts.removed = bits & 2 != 0;
            facts.sends_unseen = bits & 4 != 0;
            if standing == Standing::FirstAside {
                facts.received = 0;
            }
            facts.refused.insert("Salad.".to_owned(), 1);
            for check in [Check::Pending, Check::Clear, Check::Unsure] {
                let refused = decision(&facts, now, Event::Draft("Salad.", check));
                assert_eq!(refused, Step::Remember, "{standing:?} {bits} {check:?}");
                let other = decision(&facts, now, Event::Draft("Curry.", check));
                assert_ne!(other, Step::Remember, "{standing:?} {bits} {check:?}");
            }
        }
    }
}
