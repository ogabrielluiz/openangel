use super::*;

#[test]
fn stored_events_match_the_schema_version_fixture() {
    let mut db = Connection::open_in_memory().unwrap();
    format::STORE.create(&mut db, |_| Ok(0)).unwrap();
    let version: i64 = db
        .pragma_query_value(None, "user_version", |row| row.get("user_version"))
        .unwrap();
    assert_eq!(version, format::STORE.version);
    let fixture = include_str!("stored-events.jsonl");
    let (header, expected) = fixture.split_once('\n').unwrap();
    assert_eq!(
        header,
        format!(
            "# Schema version {}. Changing a record format or adding a record kind needs a new schema version, because an older binary cannot read either.",
            format::STORE_VERSION
        )
    );

    let tx = db.transaction().unwrap();
    let client = ClientId::parse("bento".into()).unwrap();
    let request = RequestId::parse("r_sample".into()).unwrap();
    let permission = PermissionId::parse("p_sample".into()).unwrap();
    tx.execute(
        "INSERT INTO clients (id, name, secret_hash, return_address) VALUES (?1, 'Bento', ?2, ?3)",
        params![client, digest("test"), "https://bento.example/return"],
    )
    .unwrap();

    let at: Timestamp = "2026-12-01T12:00:00Z".parse().unwrap();
    let agent_version = Event::Version {
        version: VersionNumber(1).next().unwrap(),
        text: AnswerText::parse("Salad today.".into()).unwrap(),
        author: Author::PersonalAgent,
    };
    let events = EVENT_KINDS.iter().map(|kind| sample(kind, at)).chain([
        (true, agent_version),
        (
            true,
            Event::Read {
                version: None,
                received: None,
                highest_received: VersionNumber::ZERO,
            },
        ),
        (
            true,
            Event::Held {
                id: "h_sample".into(),
                text: AnswerText::parse("I like soup.".into()).unwrap(),
                reason: HoldReason::WithoutNote,
            },
        ),
        (
            true,
            Event::Held {
                id: "h_sample".into(),
                text: AnswerText::parse("I like soup.".into()).unwrap(),
                reason: HoldReason::Unseen,
            },
        ),
        (
            true,
            Event::Held {
                id: "h_sample".into(),
                text: AnswerText::parse("I like soup.".into()).unwrap(),
                reason: HoldReason::NewestLost,
            },
        ),
        (
            true,
            Event::Shared {
                mode: Sharing::KeepCurrentUnseen,
            },
        ),
    ]);
    for (has_permission, event) in events {
        record(
            &tx,
            Subject {
                client: &client,
                request: &request,
                permission: has_permission.then_some(&permission),
            },
            at,
            &event,
        )
        .unwrap();
    }
    tx.commit().unwrap();

    let mut actual = String::new();
    let mut stmt = db
        .prepare("SELECT event FROM history ORDER BY row_number")
        .unwrap();
    let mut rows = stmt.query([]).unwrap();
    while let Some(row) = rows.next().unwrap() {
        actual.push_str(row.get_ref("event").unwrap().as_str().unwrap());
        actual.push('\n');
    }
    assert_eq!(actual, expected);
    for line in expected.lines() {
        serde_json::from_str::<HistoryRecord<Event>>(line).unwrap();
    }
}

fn sample(kind: &EventKind, at: Timestamp) -> (bool, Event) {
    match kind {
        EventKind::Requested => (
            false,
            Event::Requested {
                details: RequestDetails {
                    question: Question::parse("Any lunch preferences?".into()).unwrap(),
                    purpose: Purpose::parse("Recommend lunch".into()).unwrap(),
                    account: Account::parse("ana@mail.example".into()).unwrap(),
                    terms: Terms::parse(60, 10).unwrap(),
                },
                decide_by: at + DECISION_WINDOW,
            },
        ),
        EventKind::Shared => (
            true,
            Event::Shared {
                mode: Sharing::ShareOnce,
            },
        ),
        EventKind::Version => (
            true,
            Event::Version {
                version: VersionNumber(1),
                text: AnswerText::parse("I like soup.".into()).unwrap(),
                author: Author::Person,
            },
        ),
        EventKind::Read => (
            true,
            Event::Read {
                version: Some(VersionNumber(1)),
                received: Some(VersionNumber(1)),
                highest_received: VersionNumber(1),
            },
        ),
        EventKind::SetAside => (true, Event::SetAside),
        EventKind::Held => (
            true,
            Event::Held {
                id: "h_sample".into(),
                text: AnswerText::parse("I like soup.".into()).unwrap(),
                reason: HoldReason::Unsure,
            },
        ),
        EventKind::HeldSent => (
            true,
            Event::HeldSent {
                id: "h_sample".into(),
                version: VersionNumber(1),
            },
        ),
        EventKind::HeldDropped => (
            true,
            Event::HeldDropped {
                id: "h_sample".into(),
            },
        ),
        EventKind::HeldDiscarded => (
            true,
            Event::HeldDiscarded {
                id: "h_sample".into(),
            },
        ),
        EventKind::Revoked => (true, Event::Revoked),
        EventKind::Replaced => (
            true,
            Event::Replaced {
                by: PermissionId::parse("p_newer".into()).unwrap(),
            },
        ),
        EventKind::Expired => (true, Event::Expired),
        EventKind::UnreadRemoved => (true, Event::UnreadRemoved),
        EventKind::NotShared => (false, Event::NotShared),
        EventKind::DecisionLost => (true, Event::DecisionLost),
        EventKind::RequestExpired => (false, Event::RequestExpired),
        EventKind::RequestReplaced => (
            false,
            Event::RequestReplaced {
                by: RequestId::parse("r_newer".into()).unwrap(),
            },
        ),
    }
}
