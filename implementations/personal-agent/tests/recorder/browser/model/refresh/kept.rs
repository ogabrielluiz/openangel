use super::*;

async fn shared_note(visit: &Visit, model: &Listener, token: &str) -> String {
    let (id, request) = share_draft(visit, model, token, "keep=0", [vec![1], vec![1, 2]]).await;
    due(visit, &id, &request, token).await;
    id
}

async fn restart(visit: &mut Visit, listener: &Listener) {
    let model = Arc::new(
        ModelDrafter::new(
            listener.endpoint().parse().unwrap(),
            "fixture-model".into(),
            None,
            DraftEffort::Low,
        )
        .unwrap(),
    );
    visit.server.restart(model.clone(), Some(model)).await;
}

#[tokio::test]
async fn an_approved_answer_from_a_shared_note_stays_when_every_note_was_taken_out() {
    let model = Listener::start().await;
    let mut visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let id = shared_note(&visit, &model, &token).await;
    model.no_call().await;
    assert_eq!(current(&visit, &id, &token, 1).await["text"], FIRST);
    restart(&mut visit, &model).await;
    model.no_call().await;
    assert_eq!(current(&visit, &id, &token, 1).await["text"], FIRST);
}

#[tokio::test]
async fn a_shared_note_stays_out_of_both_empty_calls_and_the_approved_answer_stays() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let id = shared_note(&visit, &model, &token).await;
    model.no_call().await;
    add(&visit, "My dentist is on Tuesday.").await;
    for delay in [599, 600] {
        let mut call = model.accept().await;
        let user = call.body["messages"][1]["content"].as_str().unwrap();
        assert!(
            !user.contains(PRIVATE_NOTES[0]),
            "the shared note reached the model"
        );
        assert!(
            !user.contains(PRIVATE_NOTES[1]),
            "a removed note reached the model"
        );
        call.reply(&[]).await;
        model.no_call().await;
        visit.server.clock.advance(TimeDelta::seconds(delay));
        model.no_call().await;
        visit.server.clock.advance(TimeDelta::seconds(1));
    }
    model.no_call().await;
    assert_eq!(current(&visit, &id, &token, 1).await["text"], FIRST);
}

#[tokio::test]
async fn a_new_text_without_a_shared_note_waits_for_send_after_the_check() {
    let model = Listener::start().await;
    let mut visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let id = shared_note(&visit, &model, &token).await;
    restart(&mut visit, &model).await;
    model.no_call().await;
    assert_eq!(current(&visit, &id, &token, 1).await["text"], FIRST);
    add(&visit, LATER).await;
    reply(
        &mut model.accept().await,
        json!({"sentences":[{"text":LATER,"notes":[3]}]}),
    )
    .await;
    let mut check = model.accept().await;
    assert_eq!(
        check.body["response_format"]["json_schema"]["name"],
        "check"
    );
    reply(
        &mut check,
        json!({"verdicts":[{"sentence":1,"tells":false}]}),
    )
    .await;
    let path = format!("/permissions/{id}");
    let markup = record("after-held-without-note", held_page(&visit, &path).await).await;
    assert!(markup.contains("Your agent wrote this without one of the notes your answer comes from. Bento gets it only if you send it."));
    assert_eq!(current(&visit, &id, &token, 1).await["text"], FIRST);
    let history = visit.http().history().await;
    assert!(
        history
            .iter()
            .any(|row| row["kind"] == "held" && row["reason"] == "withoutNote")
    );
    assert!(history.iter().all(|row| row["author"] != "personalAgent"));

    decide(&visit, &path, &markup, "send").await;
    assert_eq!(current(&visit, &id, &token, 1).await["text"], LATER);
    assert_eq!(current(&visit, &id, &token, 2).await["version"], 2);
    visit.server.clock.advance(TimeDelta::seconds(60));
    add(&visit, NEXT).await;
    let mut call = model.accept().await;
    let user = call.body["messages"][1]["content"].as_str().unwrap();
    assert!(user.contains(&format!("3. {LATER}")));
    assert!(!user.contains(PRIVATE_NOTES[0]));
    reply(&mut call, json!({"sentences":[{"text":NEXT,"notes":[4]}]})).await;
    reply(
        &mut model.accept().await,
        json!({"verdicts":[{"sentence":1,"tells":false}]}),
    )
    .await;
    assert_eq!(written(&visit, &id, 3).await["author"], "personalAgent");
    assert_eq!(current(&visit, &id, &token, 2).await["text"], NEXT);
}

#[tokio::test]
async fn two_empty_replies_leave_a_typed_answer_in_place() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let connected = BENTO
        .connect(
            visit.http(),
            &token,
            Terms::new(60, 10),
            Sharing::KeepCurrent,
        )
        .await;
    let initial = current(&visit, &connected.id, &token, 1).await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    add(&visit, LATER).await;
    model.accept().await.reply(&[]).await;
    model.no_call().await;
    visit.server.clock.advance(TimeDelta::minutes(10));
    model.accept().await.reply(&[]).await;
    model.no_call().await;
    visit.server.clock.advance(TimeDelta::minutes(10));
    model.no_call().await;
    let after = current(&visit, &connected.id, &token, 1).await;
    assert_eq!(after["text"], initial["text"]);
    assert_eq!(after["version"], 1);
}
