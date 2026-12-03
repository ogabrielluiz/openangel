use super::*;

async fn aside(visit: &Visit, id: &str) {
    visit
        .http()
        .owner(Method::DELETE, &format!("/owner/answers/{id}"), Value::Null)
        .await
        .expect(204);
}

async fn revise(visit: &Visit, id: &str) {
    visit
        .http()
        .owner(
            Method::POST,
            &format!("/owner/answers/{id}"),
            json!({"text":"I like rice."}),
        )
        .await
        .expect(200);
}

async fn later(model: &Listener) {
    reply(
        &mut model.accept().await,
        json!({"sentences":[{"text":LATER,"notes":[3]}]}),
    )
    .await;
}

async fn clear(check: &mut Call) {
    reply(check, json!({"verdicts":[{"sentence":1,"tells":false}]})).await;
}

#[tokio::test]
async fn revising_or_setting_aside_during_the_check_keeps_the_persons_act() {
    for revision in [true, false] {
        let model = Listener::start().await;
        let visit = visit(&model, Duration::from_secs(2)).await;
        let token = BENTO.token(visit.http()).await;
        let (id, request) = share(&visit, &model, &token).await;
        due(&visit, &id, &request, &token).await;
        add(&visit, LATER).await;
        later(&model).await;
        let mut check = model.accept().await;
        let expected = if revision {
            revise(&visit, &id).await;
            model.no_call().await;
            json!("I like rice.")
        } else {
            aside(&visit, &id).await;
            Value::Null
        };
        clear(&mut check).await;
        if revision {
            model.no_call().await;
        } else {
            // After the person's action a fresh draft is allowed, with fresh consent.
            let _fresh = model.accept().await;
        }
        assert_eq!(current(&visit, &id, &token, 1).await["text"], expected);
        assert!(
            visit
                .http()
                .history()
                .await
                .iter()
                .all(|event| event["author"] != "personalAgent" && event["kind"] != "held")
        );
    }
}

#[tokio::test]
async fn setting_aside_during_an_unchecked_draft_requires_a_fresh_draft() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) =
        share_draft(&visit, &model, &token, "keep=0&keep=1", [vec![1], vec![2]]).await;
    due(&visit, &id, &request, &token).await;
    add(&visit, LATER).await;
    let mut stale = model.accept().await;
    aside(&visit, &id).await;
    reply(
        &mut stale,
        json!({"sentences":[{"text":LATER,"notes":[3]}]}),
    )
    .await;
    let _fresh = model.accept().await;
    assert!(current(&visit, &id, &token, 1).await.is_null());
    assert!(
        visit
            .http()
            .history()
            .await
            .iter()
            .all(|event| event["author"] != "personalAgent" && event["kind"] != "held")
    );
}

#[tokio::test]
async fn a_second_set_aside_invalidates_a_check_even_if_its_decision_is_the_same() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) = share(&visit, &model, &token).await;
    due(&visit, &id, &request, &token).await;
    aside(&visit, &id).await;
    add(&visit, LATER).await;
    later(&model).await;
    let mut check = model.accept().await;
    aside(&visit, &id).await;
    clear(&mut check).await;
    let _fresh = model.accept().await;
    assert!(
        visit
            .http()
            .history()
            .await
            .iter()
            .all(|event| event["kind"] != "held"),
        "the old check cannot hold a draft after the person's action"
    );
}

#[tokio::test]
async fn revising_replaces_the_held_text_and_records_it() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) = share(&visit, &model, &token).await;
    due(&visit, &id, &request, &token).await;
    add(&visit, LATER).await;
    later(&model).await;
    reply(
        &mut model.accept().await,
        json!({"verdicts":[{"sentence":1,"tells":true}]}),
    )
    .await;
    let path = format!("/permissions/{id}");
    let held = page(held_page(&visit, &path).await, 200).await;
    revise(&visit, &id).await;
    let revised = page(visit.get(&path).await, 200).await;
    assert!(
        !revised.contains("Waiting for you"),
        "revision removed the held form"
    );
    assert!(
        visit
            .http()
            .history()
            .await
            .iter()
            .any(|event| { event["kind"] == "heldDiscarded" && event["id"] == held_id(&held) }),
        "revision recorded which held text it replaced"
    );
}

#[tokio::test]
async fn a_company_read_and_a_new_note_leave_send_working() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) = share(&visit, &model, &token).await;
    due(&visit, &id, &request, &token).await;
    add(&visit, LATER).await;
    later(&model).await;
    reply(
        &mut model.accept().await,
        json!({"verdicts":[{"sentence":1,"tells":true}]}),
    )
    .await;
    let path = format!("/permissions/{id}");
    let held = page(held_page(&visit, &path).await, 200).await;
    assert_eq!(current(&visit, &id, &token, 1).await["text"], FIRST);
    add(&visit, NEXT).await;
    model.no_call().await;
    decide(&visit, &path, &held, "send").await;
    assert_eq!(current(&visit, &id, &token, 1).await["text"], LATER);
}
