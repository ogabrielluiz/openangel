use std::time::Duration;

use reqwest::Method;
use serde_json::json;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
    time::timeout,
};

use crate::support::*;

pub(super) async fn expect_before_body(
    http: &Http,
    path: &str,
    token: Option<&str>,
    expected: u16,
) {
    let address = http.base.strip_prefix("http://").unwrap();
    let auth = token
        .map(|token| format!("Authorization: Bearer {token}\r\n"))
        .unwrap_or_default();
    let mut connection = TcpStream::connect(address).await.unwrap();
    let headers = format!(
        "POST {path} HTTP/1.1\r\nHost: {address}\r\n{auth}\
         Content-Type: application/json\r\nContent-Length: 65537\r\n\
         Expect: 100-continue\r\n\r\n"
    );
    connection.write_all(headers.as_bytes()).await.unwrap();
    let mut status = String::new();
    timeout(
        Duration::from_secs(3),
        BufReader::new(connection).read_line(&mut status),
    )
    .await
    .expect("the server must respond before the body is sent")
    .unwrap();
    assert!(
        status.starts_with(&format!("HTTP/1.1 {expected} ")),
        "{path}: {status:?}"
    );
}

#[tokio::test]
async fn owner_requests_without_a_token_are_refused_before_sending_the_body() {
    let server = Server::start().await;
    expect_before_body(&server.http, "/owner/notes", None, 401).await;
}

#[tokio::test]
async fn authenticated_owner_requests_limit_bodies_by_byte() {
    let server = Server::start().await;
    let prefix = r#"{"text":"Note."}"#;
    for (bytes, status) in [(64 * 1024, 201), (64 * 1024 + 1, 413)] {
        let body = format!("{prefix}{}", " ".repeat(bytes - prefix.len()));
        server
            .http
            .owner(Method::POST, "/owner/notes", json!(body))
            .await
            .expect(status);
    }
}

#[tokio::test]
async fn decision_validates_and_preserves_exact_single_line_text() {
    let server = Server::start().await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    let handle = super::support::request(http, &token).await;
    let mut decision = BENTO.share(Sharing::KeepCurrent);
    let text = format!(" {} ", "🍲".repeat(998));
    for invalid in [
        format!("{text} "),
        "two\nlines".into(),
        "two\u{2028}lines".into(),
        "".into(),
    ] {
        decision["text"] = json!(invalid);
        http.decide(&handle, decision.clone()).await.problem(422);
    }
    decision["text"] = json!(text);
    let id = permission_from(&destination(http.decide(&handle, decision).await));
    let read = http
        .read_with_request(&id, &token, &handle)
        .await
        .expect(200);
    assert_eq!(read.body["answer"]["text"], text);
}

#[tokio::test]
async fn owner_authentication_precedes_dispatch_and_json_validation() {
    let server = Server::start().await;
    let http = &server.http;
    for (method, path) in [
        (Method::PUT, "/owner/clients"),
        (Method::GET, "/owner/requests/x"),
        (Method::PATCH, "/owner/permissions/x"),
        (Method::GET, "/owner/nonexistent"),
    ] {
        http.send(method, path, None, serde_json::Value::Null)
            .await
            .problem(401);
    }
    http.owner(Method::POST, "/owner/clients", json!("{"))
        .await
        .problem(400);
    for id in ["".to_owned(), "it's(me)".to_owned(), "a".repeat(129)] {
        http.owner(
            Method::POST,
            "/owner/clients",
            json!({"clientId": id, "name": "Bento"}),
        )
        .await
        .problem(422);
    }
    http.owner(
        Method::POST,
        "/owner/clients",
        json!({"clientId": 42, "name": "Bento"}),
    )
    .await
    .problem(422);
    let token = BENTO.token(http).await;
    let handle = super::support::request(http, &token).await;
    let mut decision = BENTO.share(Sharing::KeepCurrent);
    decision["mode"] = json!("occasionally");
    http.decide(&handle, decision).await.problem(422);
    http.owner(Method::POST, "/owner/clients", BENTO.registration())
        .await
        .problem(409);
}

#[tokio::test]
async fn forbidden_lines_are_refused_in_requests_decisions_and_company_names() {
    let server = Server::start().await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    let handle = request(http, &token).await;
    let before = http.history().await;
    let mut invalid = [
        '\n', '\r', '\u{000b}', '\u{000c}', '\u{0085}', '\u{2028}', '\u{2029}', '\t', '\u{0000}',
        '\u{001b}', '\u{007f}', '\u{009f}', '\u{061c}', '\u{200e}', '\u{200f}',
    ]
    .into_iter()
    .chain('\u{202a}'..='\u{202e}')
    .chain('\u{2066}'..='\u{2069}')
    .map(|character| format!("before{character}after"))
    .collect::<Vec<_>>();
    invalid.extend(["   ".to_owned(), "\u{00a0}\u{2003}".to_owned()]);

    for line in invalid {
        for field in ["question", "purpose", "account"] {
            let mut body = BENTO.ask_body(Terms::new(60, 10));
            body[field] = json!(line);
            http.ask(Some(&token), body).await.problem(400);
        }
        let mut decision = BENTO.share(Sharing::KeepCurrent);
        decision["text"] = json!(line);
        http.decide(&handle, decision).await.problem(422);

        let mut registration = TIFFIN.registration();
        registration["name"] = json!(line);
        http.owner(Method::POST, "/owner/clients", registration)
            .await
            .problem(422);
    }

    assert_eq!(http.history().await, before);
    TIFFIN.register(http).await;
    http.decide(&handle, BENTO.share(Sharing::KeepCurrent))
        .await
        .expect(200);
}

#[tokio::test]
async fn a_share_decision_requires_an_explicit_mode() {
    let server = Server::start().await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    let handle = request(http, &token).await;
    http.decide(&handle, json!({"decision":"share", "text":BENTO.answer}))
        .await
        .problem(422);
    http.decide(&handle, BENTO.share(Sharing::ShareOnce))
        .await
        .expect(200);
}

#[tokio::test]
async fn answers_refuse_default_ignorable_characters_on_every_approval_path() {
    let server = Server::start().await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    let connected = BENTO
        .connect(http, &token, Terms::new(60, 10), Sharing::KeepCurrent)
        .await;

    let request = TIFFIN.request(http, &token).await;

    for character in ['\u{ad}', '\u{200b}', '\u{200d}', '\u{fe0f}', '\u{e0041}'] {
        let text = format!("Some{character} text");
        let mut decision = BENTO.share(Sharing::KeepCurrent);
        decision["text"] = json!(text);
        let refused = http.decide(&request, decision).await.problem(422);
        assert!(
            refused.body["detail"]
                .as_str()
                .unwrap()
                .contains("a screen may leave out"),
            "{}",
            refused.body
        );
        http.owner(
            Method::POST,
            &format!("/owner/answers/{}", connected.id),
            json!({"text": text}),
        )
        .await
        .problem(422);
    }
    http.decide(&request, BENTO.share(Sharing::KeepCurrent))
        .await
        .expect(200);
    assert_eq!(
        http.read_received(&connected.id, &token, 1)
            .await
            .expect(200)
            .body["answer"]["version"],
        1
    );
}

#[tokio::test]
async fn request_members_refuse_default_ignorable_characters_before_recording() {
    let server = Server::start().await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    let before = http.history().await;

    for member in ["question", "purpose", "account"] {
        let mut body = BENTO.ask_body(Terms::new(60, 10));
        body[member] = json!("May I include a zero-width space?\u{200b}");
        http.ask(Some(&token), body).await.problem(400);
        assert_eq!(http.history().await, before, "{member} created a request");
    }
}
