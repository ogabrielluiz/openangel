use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::TimeDelta;
use openangel_agent::ports::Clock;
use reqwest::Method;
use serde_json::{Value, json};

use crate::support::*;

#[tokio::test]
async fn a_token_covers_one_company_and_can_precede_approval() {
    let server = Server::start().await;
    let http = &server.http;
    let secret = BENTO.register(http).await;
    let mint = http.token(BENTO.id, &secret).await.expect(200);
    let token = field(&mint.body, "access_token");
    assert!(!token.is_empty());
    assert_eq!(
        mint.body,
        json!({
            "access_token": token, "token_type": "Bearer",
            "expires_in": mint.body["expires_in"],
        })
    );
    assert!(mint.body["expires_in"].as_i64().unwrap() > 0);
    assert_eq!(mint.response["headers"]["cache-control"], "no-store");
    assert_eq!(mint.response["headers"]["pragma"], "no-cache");
    assert_eq!(mint.response["headers"]["content-type"], "application/json");

    // The reply never tells whether the person sees each new text first.
    for (mode, ask_by) in [
        (Sharing::KeepCurrent, Value::Null),
        (Sharing::KeepCurrentUnseen, Value::Null),
        (
            Sharing::ShareOnce,
            json!(server.clock.now() + TimeDelta::seconds(15)),
        ),
    ] {
        let Connected { id, request, .. } =
            BENTO.connect(http, &token, Terms::new(15, 15), mode).await;
        assert!(request.starts_with("r_"));
        assert!(
            id.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        );
        let read = http.read_received(&id, &token, 1).await.expect(200);
        assert_eq!(read.response["headers"]["content-type"], "application/json");
        assert_eq!(read.response["headers"]["cache-control"], "no-store");
        assert_eq!(
            read.body,
            json!({
                "status": "active", "question": BENTO.question, "purpose": BENTO.purpose,
                "askBy": ask_by,
                "answer": {"text": BENTO.answer, "version": 1, "useBy": "2026-12-01T12:00:15Z"},
            })
        );
    }
    let second_token = TIFFIN.token(http).await;
    let tiffin = TIFFIN
        .connect(
            http,
            &second_token,
            Terms::new(60, 60),
            Sharing::KeepCurrent,
        )
        .await
        .id;
    let unknown = http.read_received("unknown", &token, 1).await.problem(404);
    for id in [tiffin.as_str(), "bad%3Aid", "%FF"] {
        let denied = http.read_received(id, &token, 1).await.problem(404);
        assert_eq!(denied.raw.as_bytes(), unknown.raw.as_bytes());
        assert_eq!(denied.response["headers"], unknown.response["headers"]);
    }
    for id in [tiffin.as_str(), "unknown", "bad%3Aid"] {
        for token in [None, Some("unknown")] {
            let response = http.read(id, token).await.problem(401);
            let challenge = if token.is_some() {
                "Bearer error=\"invalid_token\""
            } else {
                "Bearer"
            };
            assert_eq!(response.response["headers"]["www-authenticate"], challenge);
        }
    }

    http.send(
        Method::GET,
        "/owner/permissions",
        Some(&bearer(&token)),
        Value::Null,
    )
    .await
    .problem(401);
    for method in [Method::HEAD, Method::POST] {
        let response = http
            .send(
                method.clone(),
                &format!("/openangel/permissions/{tiffin}"),
                Some(&bearer(&token)),
                Value::Null,
            )
            .await;
        if method == Method::HEAD {
            response.expect(405);
        } else {
            response.problem(405);
        }
    }
}

#[tokio::test]
async fn token_requests_use_basic_and_oauth_errors() {
    let server = Server::start().await;
    let http = &server.http;
    let id = "Cafe_42";
    let registration = http
        .owner(
            Method::POST,
            "/owner/clients",
            json!({"clientId": id, "name": "Café", "returnAddress": "http://127.0.0.1/return"}),
        )
        .await
        .expect(201)
        .body;
    let secret = field(&registration, "clientSecret");
    http.token(id, &secret).await.expect(200);
    for (client, password) in [(id, "wrong"), ("unknown", secret.as_str())] {
        http.token(client, password)
            .await
            .token_error(401, "invalid_client");
    }
    for auth in [None, Some("Basic !"), Some("Bearer wrong")] {
        http.send(
            Method::POST,
            "/openangel/token",
            auth,
            json!("grant_type=client_credentials"),
        )
        .await
        .token_error(401, "invalid_client");
    }

    let auth = basic(id, &secret);
    let percent_encoded = format!("Basic {}", STANDARD.encode(format!("C%61fe_42:{secret}")));
    http.send(
        Method::POST,
        "/openangel/token",
        Some(&percent_encoded),
        json!("grant_type=client_credentials"),
    )
    .await
    .expect(200);
    for (form, error) in [
        ("", "invalid_request"),
        ("grant_type=", "invalid_request"),
        ("grant_type=other", "unsupported_grant_type"),
        (
            "grant_type=client_credentials&grant_type=client_credentials",
            "invalid_request",
        ),
    ] {
        http.send(Method::POST, "/openangel/token", Some(&auth), json!(form))
            .await
            .token_error(400, error);
    }
    let with_unknown_parameter = http
        .send(
            Method::POST,
            "/openangel/token",
            Some(&auth),
            json!("grant_type=client_credentials&scope=menu"),
        )
        .await
        .expect(200);
    assert_eq!(with_unknown_parameter.body["token_type"], "Bearer");
    http.send(
        Method::POST,
        "/openangel/token",
        Some(&auth),
        json!({"grant_type": "client_credentials"}),
    )
    .await
    .token_error(400, "invalid_request");
    http.send_typed(
        Method::POST,
        "/openangel/token",
        Some(&auth),
        json!("grant_type=client_credentials"),
        "application/x-www-form-urlencoded-suffix",
    )
    .await
    .token_error(400, "invalid_request");
    http.send_typed(
        Method::POST,
        "/openangel/token",
        Some(&auth),
        json!("grant_type=client_credentials"),
        "Application/X-Www-Form-Urlencoded; charset=UTF-8",
    )
    .await
    .expect(200);
}

#[tokio::test]
async fn overlapping_tokens_expire_at_their_advertised_instants() {
    let server = Server::start().await;
    let http = &server.http;
    let secret = BENTO.register(http).await;
    let first = http.token(BENTO.id, &secret).await.expect(200).body;
    let older = field(&first, "access_token");
    let id = BENTO
        .connect(http, &older, Terms::new(180, 180), Sharing::KeepCurrent)
        .await
        .id;
    server.clock.advance(TimeDelta::seconds(1));
    let newer = field(
        &http.token(BENTO.id, &secret).await.expect(200).body,
        "access_token",
    );
    assert_ne!(older, newer);
    server.clock.advance(
        TimeDelta::seconds(first["expires_in"].as_i64().unwrap() - 1) - TimeDelta::milliseconds(1),
    );
    http.read_received(&id, &older, 1).await.expect(200);
    server.clock.advance(TimeDelta::milliseconds(1));
    let expired = http.read_received(&id, &older, 1).await.problem(401);
    assert_eq!(
        expired.response["headers"]["www-authenticate"],
        "Bearer error=\"invalid_token\""
    );
    http.read_received(&id, &newer, 1).await.expect(200);
}

#[tokio::test]
async fn deadlines_follow_the_approved_mode_and_stay_within_thirty_days() {
    let server = Server::start().await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    let maximum = TimeDelta::days(30).num_seconds();
    let keep_id = BENTO
        .connect(
            http,
            &token,
            Terms::new(maximum, maximum),
            Sharing::KeepCurrent,
        )
        .await
        .id;
    let long_id = TIFFIN
        .connect(
            http,
            &token,
            Terms::new(maximum, maximum),
            Sharing::ShareOnce,
        )
        .await
        .id;
    let once = Fixture {
        question: "What do you like for breakfast?",
        ..BENTO
    };
    let once_id = once
        .connect(http, &token, Terms::new(10, 10), Sharing::ShareOnce)
        .await
        .id;
    let start = server.clock.now();
    for seconds in [0, 4, 5] {
        server.clock.advance(TimeDelta::seconds(seconds));
        let keep_read = http
            .read_received(&keep_id, &token, 1)
            .await
            .expect(200)
            .body;
        assert!(keep_read["askBy"].is_null());
        assert_eq!(
            time(&keep_read["answer"]["useBy"]),
            server.clock.now() + TimeDelta::days(30)
        );
        for (lasts, id) in [(10, &once_id), (maximum, &long_id)] {
            let read = http.read_received(id, &token, 1).await.expect(200).body;
            assert_eq!(read["status"], "active");
            assert_eq!(time(&read["askBy"]), start + TimeDelta::seconds(lasts));
            assert_eq!(read["answer"]["useBy"], read["askBy"]);
            assert_eq!(read["answer"]["version"], 1);
        }
    }
    server.clock.advance(TimeDelta::seconds(1));
    let expired = http
        .read_received(&once_id, &token, 1)
        .await
        .expect(200)
        .body;
    assert_eq!(
        expired,
        json!({
            "status": "expired", "question": once.question, "purpose": once.purpose,
            "askBy": start + TimeDelta::seconds(10), "answer": null,
        })
    );
    http.owner(
        Method::DELETE,
        &format!("/owner/permissions/{keep_id}"),
        Value::Null,
    )
    .await
    .expect(204);
    let revoked = http
        .read_received(&keep_id, &token, 1)
        .await
        .expect(200)
        .body;
    assert_eq!(
        revoked,
        json!({
            "status": "revoked", "question": BENTO.question, "purpose": BENTO.purpose,
            "askBy": null, "answer": null,
        })
    );
    http.read_received(&long_id, &token, 1).await.expect(200);
}
