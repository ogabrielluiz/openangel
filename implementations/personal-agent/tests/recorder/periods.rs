use crate::support::*;
use chrono::TimeDelta;
use openangel_agent::ports::Clock;
use reqwest::Method;
use serde_json::{Value, json};

#[tokio::test]
async fn share_once_uses_both_periods_and_owner_edits_take_effect() {
    let server = Server::start().await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    let handle = request(http, &token).await;
    let id = permission_from(&destination(
        http.decide(&handle, BENTO.share(Sharing::ShareOnce)).await,
    ));
    let start = server.clock.now();
    server.clock.advance(TimeDelta::seconds(2));
    let read = http
        .read_with_request(&id, &token, &handle)
        .await
        .expect(200)
        .body;
    assert_eq!(time(&read["askBy"]), start + TimeDelta::seconds(60));
    assert_eq!(
        time(&read["answer"]["useBy"]),
        start + TimeDelta::seconds(12)
    );
    let answers = format!("/owner/answers/{id}");
    let revised = "I like Thai curries.";
    http.owner(Method::POST, &answers, json!({"text": revised}))
        .await
        .expect(200);
    server.clock.advance(TimeDelta::seconds(56));
    let read = http
        .read(&format!("{id}?received=1"), Some(&token))
        .await
        .expect(200)
        .body;
    assert_eq!(read["answer"]["text"], revised);
    assert_eq!(read["answer"]["version"], 2);
    assert_eq!(read["answer"]["useBy"], read["askBy"]);
    assert_eq!(time(&read["askBy"]), start + TimeDelta::seconds(60));
    let versions = http
        .owner(Method::GET, &answers, Value::Null)
        .await
        .expect(200)
        .body;
    assert_eq!(
        versions["versions"][1],
        json!({
            "version": 2, "text": revised, "effectiveAt": start + TimeDelta::seconds(2), "author": "person",
        })
    );
    let events = http.history().await;
    let version = events
        .iter()
        .find(|row| row["kind"] == "version" && row["version"] == 2)
        .unwrap();
    assert_eq!(version["at"], versions["versions"][1]["effectiveAt"]);
    assert_eq!(version["author"], "person");
}

#[tokio::test]
async fn requests_require_an_object_with_five_valid_members() {
    let server = Server::start().await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    http.ask(Some(&token), BENTO.ask_body(Terms::new(1, 2592000)))
        .await
        .expect(201);
    http.ask(Some(&token), BENTO.ask_body(Terms::new(2592000, 1)))
        .await
        .expect(201);
    for (lasts, stop_within) in [(0, 1), (1, 0), (2592001, 1), (1, 2592001)] {
        http.ask(Some(&token), BENTO.ask_body(Terms::new(lasts, stop_within)))
            .await
            .problem(400);
    }
    for (member, limit) in [("question", 500), ("purpose", 500), ("account", 200)] {
        let mut body = BENTO.ask_body(Terms::new(1, 1));
        body[member] = json!("🍲".repeat(limit));
        http.ask(Some(&token), body.clone()).await.expect(201);
        for invalid in [
            "".to_owned(),
            format!("two{}lines", char::from(133)),
            "🍲".repeat(limit + 1),
        ] {
            body[member] = json!(invalid);
            http.ask(Some(&token), body.clone()).await.problem(400);
        }
        body.as_object_mut().unwrap().remove(member);
        http.ask(Some(&token), body).await.problem(400);
    }
    http.ask(Some(&token), json!(["q", "p", "a", 1, 1]))
        .await
        .problem(400);
    http.ask(Some(&token), json!("{")).await.problem(400);
    http.send_typed(
        Method::POST,
        "/openangel/permissions",
        Some(&bearer(&token)),
        json!(BENTO.ask_body(Terms::new(1, 1)).to_string()),
        "text/plain",
    )
    .await
    .problem(400);
}

#[tokio::test]
async fn share_once_stays_revoked_after_its_deadline() {
    let server = Server::start().await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    let permission = BENTO
        .connect(http, &token, Terms::new(60, 10), Sharing::ShareOnce)
        .await;
    server.clock.advance(TimeDelta::seconds(59));
    http.owner(
        Method::DELETE,
        &format!("/owner/permissions/{}", permission.id),
        Value::Null,
    )
    .await
    .expect(204);
    server.clock.advance(TimeDelta::seconds(2));
    let read = http
        .read_received(&permission.id, &token, 1)
        .await
        .expect(200);
    assert_eq!(read.body["status"], "revoked");
    assert_eq!(read.body["answer"], Value::Null);
}

#[tokio::test]
async fn share_once_stays_expired_when_the_clock_steps_back() {
    let server = Server::start().await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    let permission = BENTO
        .connect(http, &token, Terms::new(60, 10), Sharing::ShareOnce)
        .await;
    server.clock.advance(TimeDelta::seconds(61));
    let ended = http
        .read_received(&permission.id, &token, 1)
        .await
        .expect(200);
    assert_eq!(ended.body["status"], "expired");
    server.clock.advance(TimeDelta::seconds(-30));
    let later = http
        .read_received(&permission.id, &token, 1)
        .await
        .expect(200);
    assert_eq!(later.body["status"], "expired");
    assert_eq!(later.body["answer"], Value::Null);
}

#[tokio::test]
async fn stopping_an_ended_permission_preserves_its_state_and_history() {
    let server = Server::start().await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    let permission = BENTO
        .connect(http, &token, Terms::new(60, 10), Sharing::ShareOnce)
        .await;
    server.clock.advance(TimeDelta::seconds(60));
    let read = http
        .read_received(&permission.id, &token, 1)
        .await
        .expect(200);
    assert_eq!(read.body["status"], "expired");
    let before = http.history().await;

    http.owner(
        Method::DELETE,
        &format!("/owner/permissions/{}", permission.id),
        Value::Null,
    )
    .await
    .expect(204);
    assert_eq!(http.history().await, before);
    let after = http
        .read_received(&permission.id, &token, 1)
        .await
        .expect(200);
    assert_eq!(after.body, read.body);
}
