use super::*;

async fn draft(call: &mut Call, text: &str, notes: &[i64]) {
    reply(call, json!({"sentences":[{"text":text,"notes":notes}]})).await;
}

fn local(listener: &Listener) -> Arc<ModelDrafter> {
    Arc::new(
        ModelDrafter::new(
            listener.endpoint().parse().unwrap(),
            "fixture-model".into(),
            None,
            DraftEffort::Low,
        )
        .unwrap(),
    )
}

#[tokio::test]
async fn held_text_and_its_inputs_survive_restart_and_drop() {
    let model = Listener::start().await;
    let mut visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) = share(&visit, &model, &token).await;
    due(&visit, &id, &request, &token).await;
    add(&visit, LATER).await;
    draft(&mut model.accept().await, LATER, &[3]).await;
    let mut check = model.accept().await;
    check
        .send("500 Internal Server Error", "", "private error body")
        .await
        .unwrap();
    let path = format!("/permissions/{id}");
    let original = page(held_page(&visit, &path).await, 200).await;
    let local = local(&model);
    visit
        .server
        .restart(local.clone(), Some(local.clone()))
        .await;
    let restarted = page(visit.get(&path).await, 200).await;
    assert_eq!(held_id(&original), held_id(&restarted));
    assert!(restarted.contains(LATER));
    assert_eq!(current(&visit, &id, &token, 1).await["text"], FIRST);
    model.no_call().await;
    decide(&visit, &path, &restarted, "drop").await;
    visit.server.restart(local.clone(), Some(local)).await;
    assert_eq!(current(&visit, &id, &token, 1).await["text"], FIRST);
    assert!(
        !page(visit.get(&path).await, 200)
            .await
            .contains("Waiting for you")
    );
    model.no_call().await;
}

#[tokio::test]
async fn malformed_citations_are_failed_calls_and_retry_only_when_due() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) = share(&visit, &model, &token).await;
    due(&visit, &id, &request, &token).await;
    add(&visit, LATER).await;
    for (text, notes) in [
        (LATER, &[][..]),
        (LATER, &[99][..]),
        (LATER, &[2][..]),
        ("I like soup (notes: 11).", &[3][..]),
        ("I like soup, see note 11.", &[3][..]),
    ] {
        draft(&mut model.accept().await, text, notes).await;
        model.no_call().await;
        assert_eq!(current(&visit, &id, &token, 1).await["text"], FIRST);
        assert!(
            !page(visit.get(&format!("/permissions/{id}")).await, 200)
                .await
                .contains("Waiting for you")
        );
        model.no_call().await;
        visit.server.clock.advance(TimeDelta::minutes(10));
    }
    draft(&mut model.accept().await, LATER, &[3]).await;
    let mut check = model.accept().await;
    reply(
        &mut check,
        json!({"verdicts":[{"sentence":1,"tells":false}]}),
    )
    .await;
    assert_eq!(written(&visit, &id, 2).await["text"], LATER);
}

#[tokio::test]
async fn file_drafter_cannot_release_a_removed_sentence() {
    let visit = Visit::start(Script::new(&[FIRST, SECOND])).await;
    let token = BENTO.token(visit.http()).await;
    let request = request(visit.http(), &token).await;
    let path = format!("{CONNECT}{request}");
    let markup = page(visit.get(&path).await, 200).await;
    let result = visit
        .post(
            &path,
            &format!(
                "{}&decision=share&mode=current&keep=0",
                checked_preview(&markup)
            ),
        )
        .await;
    let id = result.headers()[header::REFRESH]
        .to_str()
        .unwrap()
        .split_once("&permission=")
        .unwrap()
        .1;
    due(&visit, id, &request, &token).await;
    add(&visit, LATER).await;
    let markup = page(held_page(&visit, &format!("/permissions/{id}")).await, 200).await;
    assert!(markup.contains("Your agent is not sure"));
    assert_eq!(current(&visit, id, &token, 1).await["text"], FIRST);
}

#[tokio::test]
async fn a_queued_page_goes_ahead_of_the_check() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request_id) = share(&visit, &model, &token).await;
    due(&visit, &id, &request_id, &token).await;
    add(&visit, LATER).await;
    let mut background = model.accept().await;
    let page_path = format!("{CONNECT}{}", request(visit.http(), &token).await);
    writing(&visit, &page_path).await;
    draft(&mut background, LATER, &[3]).await;
    let mut foreground = model.accept().await;
    assert_eq!(
        foreground.body["response_format"]["json_schema"]["name"],
        "draft"
    );
    model.no_call().await;
    foreground.reply(&[FIRST]).await;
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
    assert_eq!(written(&visit, &id, 2).await["text"], LATER);
}

#[tokio::test]
async fn removal_tracks_a_fixed_number_across_the_bound_and_only_for_one_permission() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    for _ in 0..48 {
        add(&visit, "Other note.").await;
    }
    add(&visit, "The kept note.").await;
    let removed = "The removed note.";
    add(&visit, removed).await;
    let request_id = request(visit.http(), &token).await;
    let path = format!("{CONNECT}{request_id}");
    let (response, ()) = tokio::join!(visit.get(&path), async {
        reply(
            &mut model.accept().await,
            json!({"sentences":[
                {"text":FIRST,"notes":[51]},
                {"text":SECOND,"notes":[52]}
            ]}),
        )
        .await;
    });
    let markup = page(response, 200).await;
    add(&visit, "An oversized note.".repeat(500).as_str()).await;
    add(&visit, "Between draft\r\nand decision.").await;
    let response = visit
        .post(
            &path,
            &format!(
                "{}&decision=share&mode=current&keep=0",
                checked_preview(&markup)
            ),
        )
        .await;
    let id = response.headers()[header::REFRESH]
        .to_str()
        .unwrap()
        .split_once("&permission=")
        .unwrap()
        .1;
    due(&visit, id, &request_id, &token).await;
    let mut later = model.accept().await;
    let prompt = later.body["messages"][1]["content"].as_str().unwrap();
    assert!(
        !prompt.contains(removed),
        "excluded note 52 reached the model"
    );
    assert!(!prompt.contains("An oversized note."));
    assert!(prompt.contains("54. Between draft and decision."));
    assert!(prompt.contains("51. The kept note."));
    assert!(prompt.contains("4. Other note."));
    draft(&mut later, LATER, &[54]).await;
    reply(
        &mut model.accept().await,
        json!({"verdicts":[{"sentence":1,"tells":true}]}),
    )
    .await;
    let _ = held_page(&visit, &format!("/permissions/{id}")).await;
    let other = TIFFIN.token(visit.http()).await;
    let path = format!("{CONNECT}{}", request(visit.http(), &other).await);
    let (response, ()) = tokio::join!(visit.get(&path), async {
        let mut first = model.accept().await;
        assert!(
            first.body["messages"][1]["content"]
                .as_str()
                .unwrap()
                .contains("52. The removed note.")
        );
        draft(&mut first, SECOND, &[52]).await;
    });
    assert!(page(response, 200).await.contains(SECOND));
}

#[tokio::test]
async fn setting_aside_before_the_first_read_needs_a_new_approval() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) = share(&visit, &model, &token).await;
    visit
        .http()
        .owner(Method::DELETE, &format!("/owner/answers/{id}"), Value::Null)
        .await
        .expect(204);
    draft(&mut model.accept().await, LATER, &[1]).await;
    reply(
        &mut model.accept().await,
        json!({"verdicts":[{"sentence":1,"tells":false}]}),
    )
    .await;
    let path = format!("/permissions/{id}");
    let markup = page(held_page(&visit, &path).await, 200).await;
    assert!(markup.contains("You set the answer aside, so your agent asks"));
    assert!(
        visit
            .http()
            .read_with_request(&id, &token, &request)
            .await
            .expect(200)
            .body["answer"]
            .is_null()
    );
    decide(&visit, &path, &markup, "drop").await;
    model.no_call().await;
    assert!(current(&visit, &id, &token, 0).await.is_null());
}
