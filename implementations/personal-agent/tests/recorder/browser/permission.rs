use chrono::TimeDelta;
use serde_json::{Value, json};

use super::*;

/// Shares the first sentence of the draft.
pub(super) async fn share(
    visit: &Visit,
    asks: &Fixture,
    token: &str,
    mode: &str,
) -> (String, String) {
    let id = asks.request(visit.http(), token).await;
    let path = format!("{CONNECT}{id}");
    let markup = page(visit.get(&path).await, 200).await;
    let post = format!(
        "{}&decision=share&mode={mode}&keep=0",
        checked_preview(&markup)
    );
    let reply = visit.post(&path, &post).await;
    let (_, permission) = super::choice::destination(reply, &id).await;
    (id, permission.unwrap())
}

#[tokio::test]
async fn a_permission_shows_its_state_and_last_three_reads() {
    let visit = Visit::start(Script::new(&[FIRST, SECOND])).await;
    let token = BENTO.token(visit.http()).await;
    let (request, current) = share(&visit, &BENTO, &token, "current").await;
    let path = format!("/permissions/{current}");
    let unread = page(visit.get(&path).await, 200).await;
    assert!(unread.contains("Keeping current every 1\u{a0}minute"));
    assert!(unread.contains("Bento has not read it yet."));
    assert!(unread.contains("Only this can be sent"));
    assert!(unread.contains(&format!(
        "<s>{SECOND}</s><small>Left out when you shared</small>"
    )));
    let first = visit
        .http()
        .read_with_request(&current, &token, &request)
        .await
        .expect(200);
    assert_eq!(first.body["answer"]["text"], FIRST);
    assert!(!first.raw.contains(SECOND));
    for _ in 0..3 {
        visit.server.clock.advance(TimeDelta::minutes(1));
        visit
            .http()
            .read_received(&current, &token, 1)
            .await
            .expect(200);
    }
    visit
        .http()
        .owner(
            Method::DELETE,
            &format!("/owner/answers/{current}"),
            Value::Null,
        )
        .await
        .expect(204);
    visit
        .http()
        .read_received(&current, &token, 1)
        .await
        .expect(200);
    let aside = page(visit.get(&path).await, 200).await;
    assert!(aside.contains("Keeping current every 1\u{a0}minute"));
    assert!(aside.contains("You set the answer aside on Tue 1 Dec · 12:03."));
    assert!(aside.contains("<time>Tue 1 Dec · 12:03</time><span>Nothing</span>"));
    assert_eq!(aside.matches("<time>").count(), 3);
    assert_eq!(aside.matches("<span>Version 1</span>").count(), 2);
    assert!(!aside.contains("<time>Tue 1 Dec · 12:01</time>"));
    let stop = format!("{path}/stop");
    let form = format!("csrf={}", csrf(&aside));
    for _ in 0..2 {
        let response = visit.post(&stop, &form).await;
        assert_eq!(response.status(), 303);
        assert_eq!(response.headers()[header::LOCATION], path);
    }
    let after = page(visit.get(&path).await, 200).await;
    assert!(after.contains("You stopped sharing"));
    assert!(after.contains("You stopped on Tue 1 Dec · 12:03."));
    assert!(!after.contains(">Stop sharing<"));
    let next_read = visit
        .http()
        .read_received(&current, &token, 1)
        .await
        .expect(200);
    assert_eq!(next_read.body["status"], "revoked");
    assert_eq!(next_read.body["answer"], Value::Null);
}

#[tokio::test]
async fn an_unknown_permission_shows_the_missing_page() {
    let visit = Visit::sign_in(Server::start().await).await;
    let path = "/permissions/p_other";
    let missing = page(visit.get(path).await, 404).await;
    assert!(missing.contains("There is nothing here."));

    let stop = format!("csrf={}", csrf(&missing));
    let held = format!("{stop}&held=drop&words=No&newest-note=1");
    for (action, form) in [("stop", stop), ("held", held)] {
        let unknown = page(visit.post(&format!("{path}/{action}"), &form).await, 404).await;
        assert!(unknown.contains("There is nothing here."), "{action}");
    }
}

#[tokio::test]
async fn sharing_once_ends_and_the_list_orders_newest_first() {
    let visit = Visit::start(Script::new(&[FIRST, SECOND])).await;
    let token = BENTO.token(visit.http()).await;
    let (_, current) = share(&visit, &BENTO, &token, "current").await;
    let (request, once) = share(&visit, &TIFFIN, &token, "once").await;
    let path = format!("/permissions/{once}");
    let read = visit
        .http()
        .read_with_request(&once, &token, &request)
        .await
        .expect(200);
    assert_eq!(read.body["status"], "active");
    let markup = page(visit.get(&path).await, 200).await;
    assert!(markup.contains("Shared once until Tue 1 Dec"));
    assert!(markup.contains(">Stop sharing<"));
    visit.server.clock.advance(TimeDelta::minutes(1));
    let ended = page(visit.get(&path).await, 200).await;
    assert!(ended.contains("Ended on Tue 1 Dec"));
    assert!(!ended.contains(">Stop sharing<"));
    let stop = visit
        .post(&format!("{path}/stop"), &format!("csrf={}", csrf(&ended)))
        .await;
    assert_eq!(stop.status(), 303);
    assert_eq!(stop.headers()[header::LOCATION], path);
    let read = visit
        .http()
        .read_received(&once, &token, 1)
        .await
        .expect(200);
    assert_eq!(read.body["status"], "expired");

    let home = page(visit.get("/").await, 200).await;
    assert!(home.contains("Keeping current every 1\u{a0}minute"));
    assert!(home.contains("Ended on Tue 1 Dec"));
    assert!(home.find(&once).unwrap() < home.find(&current).unwrap());
}

#[tokio::test]
async fn browser_pages_escape_company_data_and_the_draft() {
    let sentence = "I like <i>curry</i> & \"soup\".";
    let visit = Visit::start(Script::new(&[sentence, "Remove <this> & \"that\"."])).await;
    let http = visit.http();
    let registration = http.owner(Method::POST, "/owner/clients", json!({
        "clientId": "markup", "name": "B&B <Bento> \"Inc\"", "returnAddress": BENTO.return_address(),
    })).await.expect(201);
    let token = field(
        &http
            .token("markup", &field(&registration.body, "clientSecret"))
            .await
            .expect(200)
            .body,
        "access_token",
    );
    let question = "Is <b>this</b> \"escaped\" & shown as typed?";
    let purpose = "<script>alert(\"x\" & \"y\")</script>";
    let account = "\"><img src=x> & user";
    let id = field(
        &http
            .ask(
                Some(&token),
                json!({
                    "question": question, "purpose": purpose, "account": account,
                    "lastsSeconds": 90, "stopWithinSeconds": 3600,
                }),
            )
            .await
            .expect(201)
            .body,
        "request",
    );
    let path = format!("{CONNECT}{id}");
    let initial = page(visit.get(&path).await, 200).await;
    for escaped in [
        "Is &lt;b&gt;this&lt;/b&gt; &quot;escaped&quot; &amp; shown as typed?",
        "&lt;script&gt;alert(&quot;x&quot; &amp; &quot;y&quot;)&lt;/script&gt;",
        "&quot;&gt;&lt;img src=x&gt; &amp; user",
        "B&amp;B &lt;Bento&gt; &quot;Inc&quot;",
        "I like &lt;i&gt;curry&lt;/i&gt; &amp; &quot;soup&quot;.",
        "90\u{a0}seconds",
        "1\u{a0}hour",
    ] {
        assert!(initial.contains(escaped), "{escaped}");
    }
    let post = format!(
        "{}&decision=share&mode=current&keep=0",
        checked_preview(&initial)
    );
    let (_, permission) = super::choice::destination(visit.post(&path, &post).await, &id).await;
    let permission = permission.unwrap();
    http.read_with_request(&permission, &token, &id)
        .await
        .expect(200);
    let after = page(visit.get(&format!("/permissions/{permission}")).await, 200).await;
    assert!(
        after.contains("The last times B&amp;B &lt;Bento&gt; &quot;Inc&quot; read it"),
        "{after}"
    );
    for escaped in [
        "Is &lt;b&gt;this&lt;/b&gt; &quot;escaped&quot; &amp; shown as typed?",
        "&quot;&gt;&lt;img src=x&gt; &amp; user",
        "B&amp;B &lt;Bento&gt; &quot;Inc&quot;",
        "I like &lt;i&gt;curry&lt;/i&gt; &amp; &quot;soup&quot;.",
        "Remove &lt;this&gt; &amp; &quot;that&quot;.",
    ] {
        assert!(after.contains(escaped), "{escaped}");
    }
    let home = page(visit.get("/").await, 200).await;
    assert!(home.contains("B&amp;B &lt;Bento&gt; &quot;Inc&quot;"));
    for markup in [initial, after, home] {
        assert!(!markup.contains("<script"));
        assert!(!markup.contains("<img"));
    }
}
