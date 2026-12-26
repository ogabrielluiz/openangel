use crate::support::*;
use chrono::TimeDelta;
use openangel_agent::ports::Clock;
use reqwest::Method;
use serde_json::{Value, json};

async fn permissions(http: &Http) -> Vec<Value> {
    http.owner(Method::GET, "/owner/permissions", Value::Null)
        .await
        .expect(200)
        .body["permissions"]
        .as_array()
        .unwrap()
        .clone()
}

fn stored_requests(server: &Server) -> Vec<String> {
    let db = rusqlite::Connection::open(server.data.path().join("openangel.sqlite")).unwrap();
    db.prepare("SELECT id FROM requests ORDER BY rowid")
        .unwrap()
        .query_map([], |row| row.get("id"))
        .unwrap()
        .collect::<rusqlite::Result<_>>()
        .unwrap()
}

#[tokio::test]
async fn declining_creates_no_permission_and_a_decision_counts_once() {
    let server = Server::start().await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    let no = request(http, &token).await;
    let back = destination(http.decide(&no, json!({"decision": "doNotShare"})).await);
    assert_eq!(
        back.as_str(),
        format!("{}?request={no}", BENTO.return_address())
    );
    assert!(stored_requests(&server).is_empty());
    let unknown = http
        .decide("unknown", BENTO.share(Sharing::KeepCurrent))
        .await
        .problem(404);
    same_problem(
        http.decide(&no, BENTO.share(Sharing::KeepCurrent)).await,
        &unknown,
    );
    assert!(permissions(http).await.is_empty());

    let yes = request(http, &token).await;
    let (first, second) = tokio::join!(
        http.decide(&yes, BENTO.share(Sharing::KeepCurrent)),
        http.decide(&yes, BENTO.share(Sharing::ShareOnce)),
    );
    assert_eq!(
        (
            first.status.min(second.status),
            first.status.max(second.status)
        ),
        (200, 404)
    );
    same_problem(if first.status == 404 { first } else { second }, &unknown);
    let list = permissions(http).await;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["account"], "ana@mail.example");
    assert_eq!(stored_requests(&server), std::slice::from_ref(&yes));
    let events = http.history().await;
    assert_eq!(events[0]["account"], "ana@mail.example");
    assert_eq!(events[1]["kind"], "notShared");
    assert_eq!(events[1]["request"], no);
    assert_eq!(events[1]["permission"], Value::Null);
    let shared: Vec<_> = events
        .iter()
        .filter(|event| event["kind"] == "shared")
        .collect();
    assert_eq!(shared.len(), 1);
    assert_eq!(shared[0]["request"], yes);
    assert_eq!(shared[0]["permission"], list[0]["id"]);
    assert_eq!(shared[0]["mode"], list[0]["mode"]);
    let first_version = events
        .iter()
        .find(|event| event["kind"] == "version")
        .unwrap();
    assert_eq!(first_version["version"], 1);
    assert!(shared[0]["row"].as_u64().unwrap() < first_version["row"].as_u64().unwrap());
}

#[tokio::test]
async fn the_deadline_refuses_late_decisions_and_removes_unread_permissions() {
    let server = Server::start().await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    let unread = request(http, &token).await;
    let read = request(http, &token).await;
    let open = request(http, &token).await;
    let unread_id = permission_from(&destination(
        http.decide(&unread, BENTO.share(Sharing::KeepCurrent))
            .await,
    ));
    let read_id = permission_from(&destination(
        http.decide(&read, BENTO.share(Sharing::KeepCurrent)).await,
    ));
    server.clock.advance(TimeDelta::seconds(899));
    http.read_with_request(&read_id, &token, &read)
        .await
        .expect(200);
    server.clock.advance(TimeDelta::seconds(1));
    let unknown_decision = http
        .decide("unknown", BENTO.share(Sharing::KeepCurrent))
        .await
        .problem(404);
    same_problem(
        http.decide(&open, BENTO.share(Sharing::KeepCurrent)).await,
        &unknown_decision,
    );
    assert_eq!(stored_requests(&server), std::slice::from_ref(&read));
    let unknown = http
        .owner(Method::GET, "/owner/requests/unknown", Value::Null)
        .await
        .problem(404);
    same_problem(
        http.owner(Method::GET, &format!("/owner/requests/{open}"), Value::Null)
            .await,
        &unknown,
    );
    let expected = http
        .read("unknown?received=1", Some(&token))
        .await
        .problem(404);
    same_problem(
        http.read_with_request(&unread_id, &token, &unread).await,
        &expected,
    );
    http.read(&format!("{read_id}?received=1"), Some(&token))
        .await
        .expect(200);
    let list = permissions(http).await;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["id"], read_id);
    let events = http.history().await;
    let removed = events
        .iter()
        .find(|row| row["kind"] == "unreadRemoved")
        .unwrap();
    assert_eq!(removed["permission"], unread_id);
    assert_eq!(removed["request"], unread);
    assert_eq!(time(&removed["at"]), server.clock.now());
    let expired = events
        .iter()
        .find(|row| row["kind"] == "requestExpired")
        .unwrap();
    assert_eq!(expired["request"], open);
}

#[tokio::test]
async fn the_history_has_no_stop_of_a_permission_that_the_deadline_removed() {
    let server = Server::start().await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    let unread = request(http, &token).await;
    let yes = http.decide(&unread, BENTO.share(Sharing::KeepCurrent));
    let id = permission_from(&destination(yes.await));
    server.clock.advance(TimeDelta::seconds(900));

    let path = format!("/owner/permissions/{id}");
    let stop = http.owner(Method::DELETE, &path, Value::Null);
    stop.await.expect(204);
    let history = http.history().await;
    assert_eq!(history.last().unwrap()["kind"], "unreadRemoved");
}

#[tokio::test]
async fn company_return_addresses_are_fixed_https_or_loopback_http() {
    let server = Server::start().await;
    server
        .http
        .owner(
            Method::POST,
            "/owner/clients",
            json!({"clientId":"missing", "name":"Company"}),
        )
        .await
        .problem(422);
    for (index, address) in [
        "https://company.example/callback",
        "http://127.0.0.2:8080/return",
        "http://[::1]/return",
        "http://localhost/return",
        "http://company.example/return",
        "https://company.example/return?x=y",
        "https://company.example/return#",
        "https://user:pass@company.example/return",
        "/return",
    ]
    .into_iter()
    .enumerate()
    {
        let reply = server.http.owner(Method::POST, "/owner/clients", json!({
            "clientId": format!("company-{index}"), "name": "Company", "returnAddress": address,
        })).await;
        if index < 3 {
            reply.expect(201);
        } else {
            reply.problem(422);
        }
    }
}

#[tokio::test]
async fn deadlines_reached_in_one_clock_jump_are_recorded_in_time_order() {
    let server = Server::start().await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    let start = server.clock.now();

    let unread = request(http, &token).await;
    http.decide(&unread, BENTO.share(Sharing::ShareOnce))
        .await
        .expect(200);
    let open = request(http, &token).await;
    let tiffin = TIFFIN.token(http).await;
    let connected = TIFFIN
        .connect(http, &tiffin, Terms::new(1200, 10), Sharing::ShareOnce)
        .await;

    server.clock.advance(TimeDelta::seconds(1200));
    let actual: Vec<_> = http
        .history()
        .await
        .into_iter()
        .filter(|row| {
            matches!(
                row["kind"].as_str(),
                Some("expired" | "unreadRemoved" | "requestExpired")
            )
        })
        .map(|row| {
            (
                field(&row, "kind"),
                field(&row, "request"),
                time(&row["at"]),
            )
        })
        .collect();
    let expected = [
        ("expired", unread.as_str(), 60),
        ("requestExpired", open.as_str(), 900),
        ("unreadRemoved", unread.as_str(), 900),
        ("expired", connected.request.as_str(), 1200),
    ]
    .map(|(kind, request, seconds)| {
        (
            kind.to_owned(),
            request.to_owned(),
            start + TimeDelta::seconds(seconds),
        )
    });
    assert_eq!(actual, expected);
}

#[tokio::test]
async fn the_open_request_limit_is_per_company_and_refusal_writes_nothing() {
    let server = Server::start().await;
    let http = &server.http;
    let bento = BENTO.token(http).await;
    let tiffin = TIFFIN.token(http).await;
    let mut open = Vec::new();
    for _ in 0..5 {
        open.push(request(http, &bento).await);
    }
    request(http, &tiffin).await;
    let before = http.history().await;
    http.ask(Some(&bento), BENTO.ask_body(Terms::new(60, 10)))
        .await
        .problem(429);
    assert_eq!(http.history().await, before);
    http.decide(&open[0], json!({"decision":"doNotShare"}))
        .await
        .expect(200);
    request(http, &bento).await;
    http.ask(Some(&bento), BENTO.ask_body(Terms::new(60, 10)))
        .await
        .problem(429);

    server.clock.advance(TimeDelta::minutes(15));
    let expired = http
        .history()
        .await
        .into_iter()
        .filter(|row| row["kind"] == "requestExpired")
        .count();
    assert_eq!(expired, 6);
    request(http, &bento).await;
}

#[tokio::test]
async fn only_one_request_can_take_the_place_that_opens_at_decide_by() {
    let server = Server::start().await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    let ask = || http.ask(Some(&token), BENTO.ask_body(Terms::new(60, 10)));
    let first = ask().await.expect(201);
    let deadline = time(&first.body["decideBy"]);
    server.clock.advance(TimeDelta::minutes(1));
    for _ in 0..4 {
        ask().await.expect(201);
    }

    let tick = TimeDelta::milliseconds(1);
    server.clock.advance(deadline - server.clock.now() - tick);
    ask().await.problem(429);
    server.clock.advance(tick);
    let (left, right) = tokio::join!(ask(), ask());
    let mut statuses = [left.status, right.status];
    statuses.sort();
    assert_eq!(statuses, [201, 429]);
    ask().await.problem(429);
    let expired: Vec<_> = http
        .history()
        .await
        .into_iter()
        .filter(|row| row["kind"] == "requestExpired")
        .collect();
    assert_eq!(expired.len(), 1);
    assert_eq!(expired[0]["request"], first.body["request"]);
    assert_eq!(expired[0]["at"], first.body["decideBy"]);
}

#[tokio::test]
async fn fifty_ended_requests_leave_no_rows() {
    let server = Server::start().await;
    let http = &server.http;
    let secret = BENTO.register(http).await;
    for _ in 0..10 {
        let token = field(
            &http.token(BENTO.id, &secret).await.expect(200).body,
            "access_token",
        );
        let declined = request(http, &token).await;
        http.decide(&declined, json!({"decision":"doNotShare"}))
            .await
            .expect(200);
        let unread = request(http, &token).await;
        http.decide(&unread, BENTO.share(Sharing::KeepCurrent))
            .await
            .expect(200);
        for _ in 0..3 {
            request(http, &token).await;
        }
        server.clock.advance(TimeDelta::minutes(15));
    }
    permissions(http).await;
    assert!(stored_requests(&server).is_empty());
}
