use super::*;

/// A call fails after the clock moved back to before the due time. The next call is the later of
/// the due time and ten minutes after the failure, not the due time.
#[tokio::test]
async fn failure_after_moving_back_still_waits_ten_minutes() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) =
        share_draft(&visit, &model, &token, "keep=0&keep=1", [vec![1], vec![2]]).await;
    due(&visit, &id, &request, &token).await;
    add(&visit, LATER).await;
    let mut failed = model.accept().await;
    // Thirty seconds back while the call runs: the version is due again in thirty seconds.
    visit.server.clock.advance(TimeDelta::seconds(-30));
    failed
        .send("500 Internal Server Error", "", "")
        .await
        .unwrap();
    no_later_call(&model).await;
    visit.server.clock.advance(TimeDelta::seconds(30));
    let early = tokio::time::timeout(Duration::from_millis(900), model.accept()).await;
    assert!(
        early.is_err(),
        "the model was called again 30 seconds after a failed call"
    );
    visit.server.clock.advance(TimeDelta::seconds(569));
    no_later_call(&model).await;
    visit.server.clock.advance(TimeDelta::seconds(1));
    assert_eq!(numbers(&model.accept().await), [1, 2, 3]);
}

/// The reviewers' probe: a retry whose write is refused because the clock moved back does not
/// forget the failed call.
#[tokio::test]
async fn refused_retry_keeps_the_earlier_failure() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) =
        share_draft(&visit, &model, &token, "keep=0&keep=1", [vec![1], vec![2]]).await;
    due(&visit, &id, &request, &token).await;
    add(&visit, LATER).await;
    let mut failed = model.accept().await;
    failed
        .send("500 Internal Server Error", "", "")
        .await
        .unwrap();
    no_later_call(&model).await;
    visit.server.clock.advance(TimeDelta::seconds(599));
    no_later_call(&model).await;
    visit.server.clock.advance(TimeDelta::seconds(1));
    let mut retry = model.accept().await;
    visit.server.clock.advance(TimeDelta::seconds(-300));
    reply(
        &mut retry,
        json!({"sentences":[{"text":LATER,"notes":[3]}]}),
    )
    .await;
    let third = tokio::time::timeout(Duration::from_millis(900), model.accept()).await;
    let versions = visit
        .http()
        .owner(Method::GET, &format!("/owner/answers/{id}"), Value::Null)
        .await
        .expect(200)
        .body["versions"]
        .as_array()
        .unwrap()
        .len();
    assert_eq!(versions, 1, "the refused write was written");
    assert!(
        third.is_err(),
        "the model was called again before the retry time"
    );
    visit.server.clock.advance(TimeDelta::seconds(299));
    no_later_call(&model).await;
    visit.server.clock.advance(TimeDelta::seconds(1));
    let mut call = model.accept().await;
    reply(&mut call, json!({"sentences":[{"text":LATER,"notes":[3]}]})).await;
    assert_eq!(written(&visit, &id, 2).await["author"], "personalAgent");
}

#[tokio::test]
async fn a_refused_empty_reply_delays_but_does_not_count_as_the_first_empty_reply() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) =
        share_draft(&visit, &model, &token, "keep=0&keep=1", [vec![1], vec![2]]).await;
    due(&visit, &id, &request, &token).await;
    add(&visit, LATER).await;
    let mut call = model.accept().await;
    assert_eq!(numbers(&call), [1, 2, 3]);
    visit.server.clock.advance(TimeDelta::seconds(-30));
    call.reply(&[]).await;
    no_later_call(&model).await;

    for elapsed in [599, 599] {
        visit.server.clock.advance(TimeDelta::seconds(elapsed));
        no_later_call(&model).await;
        visit.server.clock.advance(TimeDelta::seconds(1));
        let mut call = model.accept().await;
        assert_eq!(numbers(&call), [1, 2, 3]);
        call.reply(&[]).await;
        no_later_call(&model).await;
    }
    visit.server.clock.advance(TimeDelta::minutes(10));
    no_later_call(&model).await;
    assert_eq!(current(&visit, &id, &token, 1).await["version"], 1);
}

#[tokio::test]
async fn each_failure_starts_its_own_ten_minute_wait() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) =
        share_draft(&visit, &model, &token, "keep=0&keep=1", [vec![1], vec![2]]).await;
    due(&visit, &id, &request, &token).await;
    add(&visit, LATER).await;
    let mut call = model.accept().await;
    for _ in 0..3 {
        call.send("500 Internal Server Error", "", "")
            .await
            .unwrap();
        no_later_call(&model).await;
        visit.server.clock.advance(TimeDelta::seconds(599));
        no_later_call(&model).await;
        visit.server.clock.advance(TimeDelta::seconds(1));
        call = model.accept().await;
        assert_eq!(numbers(&call), [1, 2, 3]);
    }
    reply(&mut call, json!({"sentences":[{"text":LATER,"notes":[3]}]})).await;
    assert_eq!(written(&visit, &id, 2).await["author"], "personalAgent");
}
