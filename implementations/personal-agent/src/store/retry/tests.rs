use super::*;

fn details() -> RequestDetails {
    RequestDetails {
        question: Question::parse("Where?".into()).unwrap(),
        purpose: Purpose::parse("Show a bench".into()).unwrap(),
        account: Account::parse("resident".into()).unwrap(),
        terms: Terms::parse(120, 15).unwrap(),
    }
}

#[test]
fn fingerprint_matches_the_stored_field_order() {
    let company = ClientId::parse("studio".into()).unwrap();
    let encoded = r#"["studio","key",{"question":"Where?","purpose":"Show a bench","account":"resident","lastsSeconds":120,"stopWithinSeconds":15}]"#;
    assert_eq!(
        fingerprint(&company, "key", &details()).unwrap(),
        digest(encoded)
    );
}

#[test]
fn only_a_committed_creation_changes_the_schedule() {
    use crate::ports::{RandomIds, SystemClock};

    let folder = tempfile::tempdir().unwrap();
    let data = DataDir::open(folder.path(), None, &RandomIds).unwrap();
    let store = Store::open(data, Arc::new(SystemClock), Arc::new(RandomIds));
    let db = Connection::open(folder.path().join("openangel.sqlite")).unwrap();
    db.execute_batch(
        "INSERT INTO clients VALUES ('studio', 'Studio', X'00', 'https://studio.example/return');
         CREATE TRIGGER fail_save BEFORE INSERT ON trial_replies
             BEGIN SELECT RAISE(ABORT, 'forced failure'); END;",
    )
    .unwrap();
    let studio = ClientId::parse("studio".into()).unwrap();
    let key = format!("{}.{:032x}", store.tokens().retry_prefix(), 1);
    let ask = |terms| store.company().keyed_request(studio.clone(), &key, terms);
    let mut changes = store.changes();
    assert!(matches!(ask(details()), Err(Failure::Internal)));
    assert!(!changes.has_changed().unwrap());
    for table in ["open_requests", "history", "trial_replies"] {
        let count: i64 = db
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(count, 0);
    }
    db.execute_batch("DROP TRIGGER fail_save").unwrap();
    let original = ask(details()).unwrap().unwrap();
    assert!(changes.has_changed().unwrap());
    changes.borrow_and_update();
    assert!(ask(details()).unwrap().unwrap() == original);
    let changed = RequestDetails {
        terms: Terms::parse(120, 16).unwrap(),
        ..details()
    };
    assert!(ask(changed).unwrap().is_none());
    assert!(!changes.has_changed().unwrap());
}

struct Fixed(Timestamp);
impl Clock for Fixed {
    fn now(&self) -> Timestamp {
        self.0
    }

    fn wait_until(&self, at: Timestamp) -> std::pin::Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(tokio::time::sleep((at - self.now()).to_std().unwrap()))
    }
}

#[test]
fn reply_expiry_is_after_now_and_within_sixty_seconds() {
    use crate::ports::RandomIds;

    let now = Timestamp::from_timestamp(1_800_000_000, 0).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let data = DataDir::open(folder.path(), None, &RandomIds).unwrap();
    let store = Store::open(data, Arc::new(Fixed(now)), Arc::new(RandomIds));
    let db = Connection::open(folder.path().join("openangel.sqlite")).unwrap();
    db.execute_batch(
        "INSERT INTO clients VALUES ('studio', 'Studio', X'00', 'https://studio.example/return');",
    )
    .unwrap();
    let ask = |seconds: i64| {
        let key = format!("{}.{:032x}", now.timestamp() + seconds, 1);
        let studio = ClientId::parse("studio".into()).unwrap();
        store.company().keyed_request(studio, &key, details())
    };
    assert!(ask(0).unwrap().is_none());
    assert!(ask(1).unwrap().is_some());
    assert!(ask(60).unwrap().is_some());
    assert!(ask(61).unwrap().is_none());

    db.execute_batch("DELETE FROM trial_clock").unwrap();
    assert!(matches!(ask(60), Err(Failure::Internal)));
    assert!(ask(61).unwrap().is_none());
}

#[test]
fn cleanup_preserves_the_connection_timeout_and_reports_non_lock_errors() {
    let mut db = Connection::open_in_memory().unwrap();
    format::STORE.create(&mut db, |_| Ok(0)).unwrap();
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
    assert!(matches!(
        schedule.advance(&db, now),
        Ok(due::Wake::Retry(None))
    ));
    assert!(schedule.replies.reported.load(Ordering::Relaxed));
    assert!(schedule.replies.pending(now));
    assert_eq!(timeout(), 123);
    assert_eq!(retired(), 0);
    assert_eq!(next_expiry(&db).unwrap(), Some(now));
    db.execute_batch("DROP TRIGGER fail_remove").unwrap();
    assert!(matches!(schedule.advance(&db, now), Ok(due::Wake::At(at)) if at.timestamp() == 2));
    assert!(!schedule.replies.reported.load(Ordering::Relaxed));
    assert!(!schedule.replies.pending(now));
    assert_eq!(timeout(), 123);
    assert_eq!(retired(), 1000);
}

#[tokio::test(start_paused = true)]
async fn contention_preserves_an_earlier_ordinary_deadline() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let mut db = Connection::open(file.path()).unwrap();
    format::STORE.create(&mut db, |_| Ok(0)).unwrap();
    db.execute_batch(
        "INSERT INTO clients VALUES ('studio', 'Studio', X'00', 'https://studio.example/return');
         INSERT INTO requests VALUES ('r_sample', 'studio', 'Where?', 'Show a bench', 'resident', 120, 15, 1030);
         INSERT INTO trial_replies VALUES ('studio', X'00', X'01', 'r_sample', 1030, 1000);",
    ).unwrap();
    let reader = Connection::open(file.path()).unwrap();
    reader
        .execute_batch("BEGIN; SELECT * FROM trial_replies;")
        .unwrap();
    let clock = Fixed(Timestamp::from_timestamp(1, 0).unwrap());
    let schedule = due::Schedule::default();
    let wake = schedule.advance(&db, clock.now()).unwrap();
    assert!(matches!(wake, due::Wake::Retry(Some(at)) if at.timestamp_millis() == 1030));
    assert!(schedule.replies.pending(clock.now()));
    reader.execute_batch("ROLLBACK").unwrap();
    let started = tokio::time::Instant::now();
    wake.wait(&clock).await;
    assert_eq!(started.elapsed(), Duration::from_millis(30));
}
