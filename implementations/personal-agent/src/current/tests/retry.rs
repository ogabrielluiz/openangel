use super::*;

#[test]
fn the_retry_time_only_counts_for_the_revision_that_failed() {
    let now = origin() + TimeDelta::hours(1);
    for (minutes_ago, failed_revision, expected) in [
        (8, 1, Step::Wait(now + TimeDelta::minutes(2))),
        (8, 0, Step::Write),
        (11, 1, Step::Write),
    ] {
        let mut facts = Facts::new();
        facts.add_note();
        facts.failed_at = Some(now - TimeDelta::minutes(minutes_ago));
        facts.failed_revision = failed_revision;
        assert_eq!(
            decision(&facts, now, Event::Ready),
            expected,
            "failed {minutes_ago} minutes ago under revision {failed_revision}"
        );
    }
}
