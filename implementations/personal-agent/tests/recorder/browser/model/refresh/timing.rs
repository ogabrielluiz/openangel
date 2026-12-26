use super::*;

#[tokio::test]
async fn receipt_does_not_shorten_how_long_the_version_stands() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) = share(&visit, &model, &token).await;
    visit
        .http()
        .read_with_request(&id, &token, &request)
        .await
        .expect(200);
    assert_eq!(current(&visit, &id, &token, 1).await["text"], FIRST);
    add(&visit, LATER).await;
    visit.server.clock.advance(TimeDelta::seconds(59));
    model.no_call().await;
    assert_eq!(current(&visit, &id, &token, 1).await["version"], 1);
    visit.server.clock.advance(TimeDelta::seconds(1));
    let mut draft = model.accept().await;
    reply(
        &mut draft,
        json!({"sentences":[{"text":LATER,"notes":[3]}]}),
    )
    .await;
    reply(
        &mut model.accept().await,
        json!({"verdicts":[{"sentence":1,"tells":false}]}),
    )
    .await;
    assert_eq!(written(&visit, &id, 2).await["text"], LATER);
}

#[tokio::test]
async fn a_queued_page_goes_ahead_of_an_unstarted_background_draft() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request_id) = share(&visit, &model, &token).await;
    due(&visit, &id, &request_id, &token).await;
    let page_path = format!("{CONNECT}{}", TIFFIN.request(visit.http(), &token).await);
    writing(&visit, &page_path).await;
    let mut blocking = model.accept().await;
    add(&visit, LATER).await;
    let next_page = format!("{CONNECT}{}", TIFFIN.request(visit.http(), &token).await);
    writing(&visit, &next_page).await;
    blocking.reply(&[FIRST]).await;
    let mut foreground = model.accept().await;
    let prompt = foreground.body["messages"][1]["content"].as_str().unwrap();
    assert!(
        prompt.contains(PRIVATE_NOTES[1]),
        "the next call is the page's, with all notes"
    );
    foreground.reply(&[FIRST]).await;
    assert!(page(visit.get(&next_page).await, 200).await.contains(FIRST));
    let draft = model.accept().await;
    let prompt = draft.body["messages"][1]["content"].as_str().unwrap();
    assert!(
        !prompt.contains(PRIVATE_NOTES[1]),
        "the background call follows the queued page"
    );
}
