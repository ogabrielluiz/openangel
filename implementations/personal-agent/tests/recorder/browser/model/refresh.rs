use super::{
    listener::{Call, completion},
    *,
};
use crate::browser::pages::record;

mod allocation;
mod allocation_edges;
mod boundaries;
mod carried;
mod crowded;
mod exclusion;
mod fixtures;
mod kept;
mod owner_actions;
mod refused;
mod restored;
mod retries;
mod seen_first;
mod timing;
mod verdicts;
mod withheld_notes;
use fixtures::*;

#[tokio::test]
async fn removed_notes_stay_out_and_only_the_identified_held_text_can_be_sent() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) = share(&visit, &model, &token).await;
    let path = format!("/permissions/{id}");
    visit
        .http()
        .read_with_request(&id, &token, &request)
        .await
        .expect(200);

    visit.server.clock.advance(TimeDelta::seconds(30));
    add(&visit, LATER).await;
    model.no_call().await;
    assert_eq!(current(&visit, &id, &token, 1).await["text"], FIRST);
    model.no_call().await;
    visit.server.clock.advance(TimeDelta::seconds(30));
    let mut call = model.accept().await;
    let user = call.body["messages"][1]["content"].as_str().unwrap();
    assert!(
        !user.contains(PRIVATE_NOTES[1]),
        "excluded note 2 reached the model"
    );
    assert!(user.contains(&format!("1. {}", PRIVATE_NOTES[0])));
    assert!(user.contains(&format!("3. {LATER}")));
    assert_eq!(current(&visit, &id, &token, 1).await["text"], FIRST);
    model.no_call().await;
    reply(&mut call, json!({"sentences":[{"text":LATER,"notes":[3]}]})).await;
    reply(
        &mut model.accept().await,
        json!({"verdicts":[{"sentence":1,"tells":true},{"sentence":1,"tells":false}]}),
    )
    .await;
    assert_blocked(&visit, &id).await;
    let first = record("after-held", held_page(&visit, &path).await).await;
    assert!(first.contains(LATER));
    assert_eq!(current(&visit, &id, &token, 1).await["text"], FIRST);
    decide(&visit, &path, &first, "drop").await;
    send_too_late(&visit, &path, &first).await;
    model.no_call().await;

    add(&visit, NEXT).await;
    reply(
        &mut model.accept().await,
        json!({"sentences":[{"text":NEXT,"notes":[4]}]}),
    )
    .await;
    reply(
        &mut model.accept().await,
        json!({"verdicts":[{"sentence":2,"tells":false}]}),
    )
    .await;
    let second = page(held_page(&visit, &path).await, 200).await;
    assert_ne!(held_id(&first), held_id(&second));
    send_too_late(&visit, &path, &first).await;
    assert_eq!(
        current(&visit, &id, &token, 1).await["text"],
        FIRST,
        "an old form sent a different held text"
    );
    decide(&visit, &path, &second, "send").await;
    assert_eq!(current(&visit, &id, &token, 1).await["text"], NEXT);
    decide(&visit, &path, &second, "send").await;
    assert_eq!(current(&visit, &id, &token, 2).await["version"], 2);
    model.no_call().await;

    let history = visit.http().history().await;
    for kind in ["held", "heldDropped", "heldSent"] {
        assert!(history.iter().any(|row| row["kind"] == kind));
    }
}

#[tokio::test]
async fn typed_answer_holds_later_texts() {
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
    current(&visit, &connected.id, &token, 1).await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    model.no_call().await;
    add(&visit, LATER).await;
    reply(
        &mut model.accept().await,
        json!({"sentences":[{"text":LATER,"notes":[3]}]}),
    )
    .await;
    let path = format!("/permissions/{}", connected.id);
    let markup = record("after-held-own", held_page(&visit, &path).await).await;
    assert!(
        markup.contains(
            "You wrote an answer yourself, so your agent asks before it sends a new one."
        )
    );
    decide(&visit, &path, &markup, "send").await;
    current(&visit, &connected.id, &token, 1).await;
    current(&visit, &connected.id, &token, 2).await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    model.no_call().await;
    add(&visit, NEXT).await;
    reply(
        &mut model.accept().await,
        json!({"sentences":[{"text":NEXT,"notes":[4]}]}),
    )
    .await;
    let markup = page(held_page(&visit, &path).await, 200).await;
    assert!(
        markup.contains(
            "You wrote an answer yourself, so your agent asks before it sends a new one."
        )
    );
    visit
        .http()
        .owner(
            Method::POST,
            &format!("/owner/answers/{}", connected.id),
            json!({"text":"I like rice."}),
        )
        .await
        .expect(200);
    send_too_late(&visit, &path, &markup).await;
    assert_eq!(
        current(&visit, &connected.id, &token, 3).await["text"],
        "I like rice."
    );
    visit.server.clock.advance(TimeDelta::seconds(60));
    model.no_call().await;
}

#[tokio::test]
async fn aside_by_person_holds_later_texts() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) = share(&visit, &model, &token).await;
    visit
        .http()
        .read_with_request(&id, &token, &request)
        .await
        .expect(200);
    current(&visit, &id, &token, 1).await;
    visit
        .http()
        .owner(Method::DELETE, &format!("/owner/answers/{id}"), Value::Null)
        .await
        .expect(204);
    assert!(current(&visit, &id, &token, 1).await.is_null());
    model.no_call().await;
    add(&visit, LATER).await;
    reply(
        &mut model.accept().await,
        json!({"sentences":[{"text":LATER,"notes":[3]}]}),
    )
    .await;
    reply(
        &mut model.accept().await,
        json!({"verdicts":[{"sentence":1,"tells":false}]}),
    )
    .await;
    let markup = record(
        "after-held-aside",
        held_page(&visit, &format!("/permissions/{id}")).await,
    )
    .await;
    assert!(markup.contains("You set the answer aside, so your agent asks"));
}

#[tokio::test]
async fn clear_check_publishes_a_new_answer_and_rewording_keeps_the_version() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) = share(&visit, &model, &token).await;
    due(&visit, &id, &request, &token).await;
    model.no_call().await;
    let home = page(visit.get("/").await, 200).await;
    let added = crate::browser::notes::keep(&visit, csrf(&home), LATER).await;
    assert_eq!(added.status(), 303);
    reply(
        &mut model.accept().await,
        json!({"sentences":[{"text":LATER,"notes":[3]}]}),
    )
    .await;
    let mut check = model.accept().await;
    assert_eq!(
        check.body,
        json!({
            "model": "fixture-model", "max_tokens": 1200, "reasoning_effort": "low",
            "messages": [
                {"role":"system","content":concat!(
                    "A person removed some sentences from an answer, because a company must not learn what those sentences say. ",
                    "You are given the removed sentences and the sentences of a new answer. For each new sentence, decide whether it would tell the ",
                    "company any of what a removed sentence says, in any wording, directly or by clear implication. When in doubt, say yes. ",
                    "Reply with JSON only: one verdict for every new sentence, by its number."
                )},
                {"role":"user","content":format!("Removed sentences:\n- {SECOND}\nNew sentences:\n1. {LATER}")}
            ],
            "response_format": {"type":"json_schema","json_schema":{"name":"check","strict":true,
                "schema":{"type":"object","properties":{"verdicts":{"type":"array","items":{
                    "type":"object","properties":{"sentence":{"type":"integer"},"tells":{"type":"boolean"}},
                    "required":["sentence","tells"],"additionalProperties":false}}},
                    "required":["verdicts"],"additionalProperties":false}}}
        })
    );
    assert_eq!(current(&visit, &id, &token, 1).await["text"], FIRST);
    model.no_call().await;
    reply(&mut check, json!({"verdicts":[{"sentence":0,"tells":false},{"sentence":1,"tells":false},{"sentence":2,"tells":false}]})).await;
    assert_eq!(written(&visit, &id, 2).await["author"], "personalAgent");
    assert_eq!(current(&visit, &id, &token, 1).await["text"], LATER);
    add(&visit, "My coat is black.").await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    model.no_call().await;
    current(&visit, &id, &token, 2).await;
    reply(
        &mut model.accept().await,
        json!({"sentences":[{"text":"For lunch, I like soup and sandwiches.","notes":[3]}]}),
    )
    .await;
    model.no_call().await;
    assert_eq!(current(&visit, &id, &token, 2).await["version"], 2);
    model.no_call().await;
    assert!(
        visit
            .http()
            .history()
            .await
            .iter()
            .any(|row| row["kind"] == "version"
                && row["version"] == 2
                && row["author"] == "personalAgent"
                && row["text"] == LATER)
    );
}

#[tokio::test]
async fn revoking_during_write_or_check_discards_the_result() {
    for checking in [false, true] {
        let model = Listener::start().await;
        let visit = visit(&model, Duration::from_secs(2)).await;
        let token = BENTO.token(visit.http()).await;
        let (id, request) = share(&visit, &model, &token).await;
        due(&visit, &id, &request, &token).await;
        add(&visit, LATER).await;
        let mut call = model.accept().await;
        let draft = json!({"sentences":[{"text":LATER,"notes":[3]}]});
        if checking {
            reply(&mut call, draft.clone()).await;
            call = model.accept().await;
        }
        visit
            .http()
            .owner(
                Method::DELETE,
                &format!("/owner/permissions/{id}"),
                Value::Null,
            )
            .await
            .expect(204);
        let body = visit
            .http()
            .read_received(&id, &token, 1)
            .await
            .expect(200)
            .body;
        assert_eq!(body["status"], "revoked");
        assert!(body["answer"].is_null());
        reply(
            &mut call,
            if checking {
                json!({"verdicts":[{"sentence":1,"tells":false}]})
            } else {
                draft
            },
        )
        .await;
        model.no_call().await;
        assert_eq!(
            visit
                .http()
                .read_received(&id, &token, 1)
                .await
                .expect(200)
                .body["status"],
            "revoked"
        );
        let history = visit.http().history().await;
        assert_eq!(
            history
                .iter()
                .filter(|row| row["kind"] == "version")
                .count(),
            1
        );
        assert!(!history.iter().any(|row| row["kind"] == "held"));
    }
}

#[tokio::test]
async fn repeated_empty_replies_keep_the_answer_and_a_new_note_brings_a_version() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) = share(&visit, &model, &token).await;
    due(&visit, &id, &request, &token).await;
    add(&visit, "I no longer eat lunch.").await;
    model.accept().await.reply(&[]).await;
    model.no_call().await;
    assert_eq!(current(&visit, &id, &token, 1).await["text"], FIRST);
    visit.server.clock.advance(TimeDelta::seconds(599));
    model.no_call().await;
    visit.server.clock.advance(TimeDelta::seconds(1));
    model.accept().await.reply(&[]).await;
    assert_eq!(current(&visit, &id, &token, 1).await["text"], FIRST);
    model.no_call().await;
    visit.server.clock.advance(TimeDelta::minutes(10));
    model.no_call().await;
    add(&visit, NEXT).await;
    reply(
        &mut model.accept().await,
        json!({"sentences":[{"text":NEXT,"notes":[4]}]}),
    )
    .await;
    reply(
        &mut model.accept().await,
        json!({"verdicts":[{"sentence":1,"tells":false}]}),
    )
    .await;
    assert_eq!(written(&visit, &id, 2).await["text"], NEXT);
    assert_eq!(current(&visit, &id, &token, 1).await["version"], 2);
}
