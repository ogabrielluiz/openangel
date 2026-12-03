use super::*;

async fn crowd(visit: &Visit, model: &Listener, token: &str) -> String {
    let (id, request) = share(visit, model, token).await;
    visit
        .http()
        .read_with_request(&id, token, &request)
        .await
        .expect(200);
    assert_eq!(current(visit, &id, token, 1).await["text"], FIRST);
    for n in 0..50 {
        add(visit, &format!("Errand number {n}.")).await;
    }
    model.no_call().await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    id
}

fn notes(call: &Call) -> &str {
    call.body["messages"][1]["content"]
        .as_str()
        .unwrap()
        .split_once("The person's notes:\n")
        .unwrap()
        .1
}

fn assert_cited_note_stays(call: &Call) {
    let notes = notes(call);
    assert!(
        notes.starts_with(&format!("1. {}\n", PRIVATE_NOTES[0])),
        "newer notes pushed out the approved answer's note"
    );
    assert!(!notes.contains(PRIVATE_NOTES[1]));
    assert_eq!(notes.lines().count(), 50);
    assert!(notes.lines().nth(1).unwrap().starts_with("4. "));
    assert!(notes.lines().last().unwrap().starts_with("52. "));
}

#[tokio::test]
async fn crowded_drafts_keep_the_cited_note_and_two_empty_replies_keep_the_answer() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let id = crowd(&visit, &model, &token).await;
    for _ in 0..2 {
        let mut call = model.accept().await;
        assert_cited_note_stays(&call);
        call.reply(&[]).await;
        model.no_call().await;
        visit.server.clock.advance(TimeDelta::minutes(10));
    }
    model.no_call().await;
    assert_eq!(current(&visit, &id, &token, 1).await["text"], FIRST);
}

#[tokio::test]
async fn a_crowded_draft_can_take_effect_without_citing_a_note_it_was_sent() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let id = crowd(&visit, &model, &token).await;
    let mut call = model.accept().await;
    assert_cited_note_stays(&call);
    let later = "I run errands at lunch.";
    reply(
        &mut call,
        json!({"sentences":[{"text":later,"notes":[52]}]}),
    )
    .await;
    reply(
        &mut model.accept().await,
        json!({"verdicts":[{"sentence":1,"tells":false}]}),
    )
    .await;
    assert_eq!(written(&visit, &id, 2).await["author"], "personalAgent");
    assert_eq!(current(&visit, &id, &token, 1).await["text"], later);
}

#[tokio::test]
async fn cited_notes_get_space_before_other_notes_in_the_character_budget() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) = share(&visit, &model, &token).await;
    due(&visit, &id, &request, &token).await;
    let too_large = "é".repeat(7_999);
    add(&visit, &too_large).await;
    add(&visit, LATER).await;
    let mut call = model.accept().await;
    let notes = notes(&call);
    assert!(
        notes.contains(PRIVATE_NOTES[0]),
        "the cited note has space reserved"
    );
    assert!(notes.contains(LATER));
    assert!(!notes.contains("éé"));
    call.reply(&[]).await;
}
