use super::*;

#[test]
fn fingerprint_matches_the_stored_field_order() {
    let company = ClientId::parse("studio".into()).unwrap();
    let details = RequestDetails {
        question: Question::parse("Where?".into()).unwrap(),
        purpose: Purpose::parse("Show a bench".into()).unwrap(),
        account: Account::parse("resident".into()).unwrap(),
        terms: Terms::parse(120, 15).unwrap(),
    };
    let encoded = r#"["studio","key",{"question":"Where?","purpose":"Show a bench","account":"resident","lastsSeconds":120,"stopWithinSeconds":15}]"#;
    assert_eq!(
        fingerprint(&company, "key", &details).unwrap(),
        digest(encoded)
    );
}

#[test]
fn reply_expiry_is_after_now_and_within_sixty_seconds() {
    let now = Timestamp::from_timestamp(1_800_000_000, 0).unwrap();
    let key = |seconds: i64| format!("{}.{:032x}", now.timestamp() + seconds, 1);
    assert!(expiry(&key(0), now).is_none());
    assert!(expiry(&key(1), now).is_some());
    assert!(expiry(&key(60), now).is_some());
    assert!(expiry(&key(61), now).is_none());
}

#[test]
fn cleanup_preserves_the_connection_timeout_and_reports_non_lock_errors() {
    let mut db = Connection::open_in_memory().unwrap();
    initialize(&mut db, Database::Empty).unwrap();
    db.busy_timeout(Duration::from_millis(123)).unwrap();
    db.execute_batch(
        "INSERT INTO clients VALUES ('studio', 'Studio', X'00', 'https://studio.example/return');
         INSERT INTO trial_replies VALUES ('studio', X'00', X'01', 'first', 90000, 1000);
         INSERT INTO trial_replies VALUES ('studio', X'01', X'02', 'second', 90000, 2000);
         CREATE TRIGGER fail_remove AFTER DELETE ON trial_replies
             BEGIN SELECT RAISE(ABORT, 'forced failure'); END;",
    )
    .unwrap();
    let now = Timestamp::from_timestamp(1, 0).unwrap();
    let schedule = due::Schedule::default();
    let timeout = || {
        db.pragma_query_value(None, "busy_timeout", |row| row.get::<_, u32>(0))
            .unwrap()
    };
    let retired = || {
        db.query_row("SELECT retired_through FROM trial_clock", [], |row| {
            row.get::<_, i64>(0)
        })
        .unwrap()
    };
    assert!(matches!(schedule.next(&db, now), Err(e) if !due::busy(&e)));
    assert_eq!(timeout(), 123);
    assert_eq!(retired(), 0);
    assert_eq!(next_expiry(&db).unwrap(), Some(now));
    db.execute_batch("DROP TRIGGER fail_remove").unwrap();
    assert!(matches!(schedule.next(&db, now), Ok(due::Wake::At(at)) if at.timestamp() == 2));
    assert_eq!(timeout(), 123);
    assert_eq!(retired(), 1000);
}
