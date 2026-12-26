use super::*;

#[test]
fn a_call_requires_a_note_newer_than_every_note_last_compared() {
    let now = origin() + TimeDelta::minutes(2);
    for (compared, available, expected) in [
        (&[1, 2][..], &[1][..], Step::Nothing),
        (&[2, 3][..], &[1, 2, 3][..], Step::Nothing),
        (&[1, 2][..], &[1, 3][..], Step::Write),
        (&[][..], &[1][..], Step::Write),
        (&[1][..], &[][..], Step::Nothing),
    ] {
        let mut facts = Facts::new();
        facts.written_from = compared.iter().copied().collect();
        facts.available = available.iter().copied().collect();
        assert_eq!(
            decision(&facts, now, Event::Ready),
            expected,
            "compared {compared:?}, available {available:?}"
        );
    }
}

#[test]
fn a_call_after_a_refusal_requires_a_note_newer_than_those_behind_the_refused_text() {
    let now = origin() + TimeDelta::minutes(2);
    for standing in [
        Standing::Answer,
        Standing::PersonAside,
        Standing::FirstAside,
    ] {
        let mut facts = Facts::new();
        facts.standing = standing;
        if standing == Standing::FirstAside {
            facts.received = 0;
        }
        facts.available = NoteIds::from([1, 2, 3]);
        facts.refused.insert("Salad.".to_owned(), 3);
        facts.refused.insert("Soup.".to_owned(), 2);
        assert_eq!(decision(&facts, now, Event::Ready), Step::Nothing);
        facts.available.insert(4);
        assert_eq!(decision(&facts, now, Event::Ready), Step::Write);
    }
}

#[test]
fn setting_the_first_answer_aside_still_allows_a_call_from_the_same_notes() {
    let now = origin() + TimeDelta::minutes(2);
    let mut facts = Facts::new();
    facts.standing = Standing::FirstAside;
    facts.sent = 1;
    facts.received = 0;
    assert_eq!(decision(&facts, now, Event::Ready), Step::Write);
    facts.available.clear();
    assert_eq!(decision(&facts, now, Event::Ready), Step::Nothing);
}
