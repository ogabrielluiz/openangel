use super::*;

#[tokio::test]
async fn an_out_of_range_tells_holds_a_text_with_complete_verdicts() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) = share(&visit, &model, &token).await;
    due(&visit, &id, &request, &token).await;
    add(&visit, LATER).await;
    reply(
        &mut model.accept().await,
        json!({"sentences":[{"text":LATER,"notes":[3]}]}),
    )
    .await;
    reply(
        &mut model.accept().await,
        json!({"verdicts":[{"sentence":0,"tells":true},{"sentence":1,"tells":false}]}),
    )
    .await;
    assert_blocked(&visit, &id).await;
    assert_eq!(current(&visit, &id, &token, 1).await["text"], FIRST);
}
