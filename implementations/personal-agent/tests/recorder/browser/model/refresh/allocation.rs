use super::*;

/// A note of more than 122 characters. The test with the long note rests on that: 122 is what
/// a note of 7,878 characters leaves of the 8,000 a call holds.
fn later(n: u32) -> String {
    let note = format!(
        "On day {n} I found that I now like a different lunch, and this note says which one and why, in a good many more words than it needs."
    );
    assert!(note.chars().count() > 122);
    note
}

async fn confirm(visit: &Visit, id: &str, token: &str, version: u32) {
    current(visit, id, token, version).await;
    current(visit, id, token, version).await;
}

/// Fifty cited notes, approved by the person.
#[tokio::test]
async fn fifty_cited_notes_leave_room_and_hold_until_approved() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    for n in 3..=50 {
        add(&visit, &format!("Lunch fact {n}.")).await;
    }
    let first: Vec<i64> = (1..=25).collect();
    let second: Vec<i64> = (26..=50).collect();
    let (id, request) = share_draft(&visit, &model, &token, "keep=0&keep=1", [first, second]).await;
    due(&visit, &id, &request, &token).await;
    let path = format!("/permissions/{id}");

    // 1. Due, arrived, no new note: no call.
    no_later_call(&model).await;
    visit.server.clock.advance(TimeDelta::minutes(15));
    no_later_call(&model).await;

    // 2. One note: a call that holds it, and the newest half of the cited notes first.
    add(&visit, &later(0)).await;
    let mut call = model.accept().await;
    let sent = numbers(&call);
    assert!(sent.contains(&51), "the new note was not sent");
    assert_eq!(sent.len(), 50, "the room was not used");
    assert!(!sent.contains(&1), "note 1 should be the one left out");
    // 3. The model answers with the current text: remembered, nothing held.
    reply(
        &mut call,
        json!({"sentences":[{"text":FIRST,"notes":[51]},{"text":SECOND,"notes":[50]}]}),
    )
    .await;
    no_later_call(&model).await;
    visit.server.clock.advance(TimeDelta::minutes(11));
    no_later_call(&model).await;
    visit.server.clock.advance(TimeDelta::minutes(15));
    no_later_call(&model).await;
    let markup = page(visit.get(&path).await, 200).await;
    assert!(!markup.contains("Waiting for you"));

    // 4. Another note: a call again, and this time a new text, which is held.
    add(&visit, &later(1)).await;
    let mut call = model.accept().await;
    let sent = numbers(&call);
    assert!(sent.contains(&52));
    reply(
        &mut call,
        json!({"sentences":[{"text":LATER,"notes":[52]}]}),
    )
    .await;
    let held = page(held_page(&visit, &path).await, 200).await;
    assert!(held.contains("without one of the notes"));
    decide(&visit, &path, &held, "send").await;
    confirm(&visit, &id, &token, 2).await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    no_later_call(&model).await;

    // 5. The sent text cites one note. A later note brings a call, and it takes effect by itself.
    add(&visit, &later(2)).await;
    let mut call = model.accept().await;
    let sent = numbers(&call);
    assert!(sent.contains(&52) && sent.contains(&53));
    reply(&mut call, json!({"sentences":[{"text":NEXT,"notes":[53]}]})).await;
    assert_eq!(written(&visit, &id, 3).await["author"], "personalAgent");
}

/// One cited note longer than half the room.
#[tokio::test]
async fn long_cited_note_makes_room_for_a_newer_note() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) =
        share_draft(&visit, &model, &token, "keep=0&keep=1", [vec![1], vec![2]]).await;
    due(&visit, &id, &request, &token).await;
    let path = format!("/permissions/{id}");
    let big = "I keep a long list of the lunches I liked ".to_owned()
        + &"and more ".repeat(870)
        + "today.";
    add(&visit, &big).await;
    let mut call = model.accept().await;
    reply(&mut call, json!({"sentences":[{"text":LATER,"notes":[3]}]})).await;
    assert_eq!(written(&visit, &id, 2).await["author"], "personalAgent");
    confirm(&visit, &id, &token, 2).await;

    // 1. Due, arrived, no new note: no call.
    visit.server.clock.advance(TimeDelta::hours(1));
    no_later_call(&model).await;

    // 2. A note: a call that holds it. The long note gives way to it.
    add(&visit, &later(0)).await;
    let mut call = model.accept().await;
    let sent = numbers(&call);
    assert!(sent.contains(&4), "the new note was not sent");
    assert!(
        !sent.contains(&3),
        "the long note was sent beside a newer one it leaves no room for"
    );
    reply(&mut call, json!({"sentences":[{"text":NEXT,"notes":[4]}]})).await;
    let held = page(held_page(&visit, &path).await, 200).await;
    assert!(held.contains("without one of the notes"));
    decide(&visit, &path, &held, "drop").await;
    no_later_call(&model).await;
    visit.server.clock.advance(TimeDelta::hours(1));
    no_later_call(&model).await;

    // 3. Another note brings a call again.
    add(&visit, &later(1)).await;
    let call = model.accept().await;
    let sent = numbers(&call);
    assert!(sent.contains(&5));
}

/// Thirty cited notes and one new: everything fits, so nothing is left out and the text takes effect by itself.
#[tokio::test]
async fn thirty_cited_notes_can_fit_with_a_new_note() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    for n in 3..=30 {
        add(&visit, &format!("Lunch fact {n}.")).await;
    }
    let first: Vec<i64> = (1..=15).collect();
    let second: Vec<i64> = (16..=30).collect();
    let (id, request) = share_draft(&visit, &model, &token, "keep=0&keep=1", [first, second]).await;
    due(&visit, &id, &request, &token).await;
    no_later_call(&model).await;
    add(&visit, &later(0)).await;
    let mut call = model.accept().await;
    let sent = numbers(&call);
    assert_eq!(sent, (1..=31).collect::<Vec<i64>>());
    reply(
        &mut call,
        json!({"sentences":[{"text":LATER,"notes":[31]}]}),
    )
    .await;
    assert_eq!(written(&visit, &id, 2).await["author"], "personalAgent");
}

/// More notes than a call holds: a new version changes which old notes travel, and that alone brings no call.
#[tokio::test]
async fn a_changed_selection_of_old_notes_does_not_start_a_call() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    for n in 3..=60 {
        add(&visit, &format!("Lunch fact {n}.")).await;
    }
    let (id, request) = share_draft(
        &visit,
        &model,
        &token,
        "keep=0&keep=1",
        [vec![11], vec![12]],
    )
    .await;
    due(&visit, &id, &request, &token).await;
    no_later_call(&model).await;
    add(&visit, &later(0)).await;
    let mut call = model.accept().await;
    reply(
        &mut call,
        json!({"sentences":[{"text":LATER,"notes":[61]}]}),
    )
    .await;
    assert_eq!(written(&visit, &id, 2).await["author"], "personalAgent");
    confirm(&visit, &id, &token, 2).await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    no_later_call(&model).await;
    add(&visit, &later(1)).await;
    let call = model.accept().await;
    assert!(numbers(&call).contains(&62));
}
