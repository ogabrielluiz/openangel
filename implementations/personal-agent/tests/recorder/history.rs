use chrono::TimeDelta;
use openangel_agent::ports::Clock;
use reqwest::Method;
use serde_json::{Value, json};

use crate::support::*;

#[tokio::test]
async fn history_records_each_read_with_the_version_received() {
    let server = Server::start().await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    let id = BENTO
        .connect(http, &token, Terms::new(120, 120), Sharing::KeepCurrent)
        .await
        .id;
    let answers = format!("/owner/answers/{id}");
    let start = server.clock.now();
    let expected_set_aside = start + TimeDelta::seconds(3);
    let mut expected_reads = vec![(start, Some(1))];
    enum Action {
        Read,
        Revise,
        SetAside,
        Revoke,
    }
    for (action, version, text) in [
        (Action::Read, Some(1), Some(BENTO.answer)),
        (Action::Read, Some(1), Some(BENTO.answer)),
        (Action::Revise, Some(2), Some("I like lentil soup.")),
        (Action::SetAside, None, None),
        (Action::Revise, Some(3), Some(BENTO.answer)),
        (Action::Revoke, None, None),
    ] {
        match action {
            Action::Revise => {
                http.owner(Method::POST, &answers, json!({"text": text}))
                    .await
                    .expect(200);
            }
            Action::SetAside => {
                http.owner(Method::DELETE, &answers, Value::Null)
                    .await
                    .expect(204);
            }
            Action::Revoke => {
                let path = format!("/owner/permissions/{id}");
                for _ in 0..2 {
                    http.owner(Method::DELETE, &path, Value::Null)
                        .await
                        .expect(204);
                }
                let aside = http.owner(Method::DELETE, &answers, Value::Null);
                aside.await.problem(404);
            }
            Action::Read => {}
        }
        server.clock.advance(TimeDelta::seconds(1));
        let read = http.read_received(&id, &token, 1).await.expect(200);
        assert_eq!(read.body["answer"]["text"], json!(text));
        assert_eq!(read.body["answer"]["version"], json!(version));
        expected_reads.push((server.clock.now(), version));
    }

    let versions = http
        .owner(Method::GET, &answers, Value::Null)
        .await
        .expect(200);
    assert_eq!(
        versions.body["versions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["version"].as_u64().unwrap())
            .collect::<Vec<_>>(),
        [1, 2, 3]
    );
    let history = http
        .owner(Method::GET, "/owner/history", Value::Null)
        .await
        .expect(200)
        .body;
    let events = history["entries"].as_array().unwrap();
    let reads: Vec<_> = events
        .iter()
        .filter(|event| event["kind"] == "read")
        .collect();
    assert_eq!(reads.len(), expected_reads.len());
    for (event, (timestamp, version)) in reads.into_iter().zip(expected_reads) {
        assert_eq!(event["clientId"], BENTO.id);
        assert_eq!(event["clientName"], BENTO.name);
        assert_eq!(event["permission"], id);
        assert_eq!(time(&event["at"]), timestamp);
        assert_eq!(event["version"], json!(version));
    }
    assert_eq!(
        events
            .iter()
            .filter(|event| event["kind"] == "revoked")
            .count(),
        1
    );

    let set_aside: Vec<_> = events
        .iter()
        .filter(|event| event["kind"] == "setAside")
        .collect();
    assert_eq!(set_aside.len(), 1);
    assert_eq!(set_aside[0]["permission"], id);
    assert_eq!(time(&set_aside[0]["at"]), expected_set_aside);

    let first = http
        .owner(Method::GET, "/owner/history?limit=2", Value::Null)
        .await
        .expect(200)
        .body;
    let after = first["after"].as_i64().unwrap();
    assert_eq!(first["entries"], json!(events[..2]));
    let next = http
        .owner(
            Method::GET,
            &format!("/owner/history?after={after}"),
            Value::Null,
        )
        .await
        .expect(200)
        .body;
    assert_eq!(next, json!({"entries": events[2..], "after": null}));
    let revoked = http
        .owner(
            Method::GET,
            "/owner/permissions?status=revoked",
            Value::Null,
        )
        .await
        .expect(200)
        .body;
    assert_eq!(revoked["permissions"][0]["id"], id);
}

#[tokio::test]
async fn share_once_can_be_revised_and_restored() {
    let server = Server::start().await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    let id = BENTO
        .connect(http, &token, Terms::new(10, 10), Sharing::ShareOnce)
        .await
        .id;
    let answers = format!("/owner/answers/{id}");
    http.owner(
        Method::POST,
        &answers,
        json!({"text": "A different answer."}),
    )
    .await
    .expect(200);
    let read = http.read_received(&id, &token, 1).await.expect(200);
    assert_eq!(read.body["answer"]["text"], "A different answer.");
    assert_eq!(read.body["answer"]["version"], 2);
    http.owner(Method::DELETE, &answers, Value::Null)
        .await
        .expect(204);
    assert_eq!(
        http.read_received(&id, &token, 1).await.expect(200).body["answer"],
        Value::Null
    );
    http.owner(Method::POST, &answers, json!({"text": BENTO.answer}))
        .await
        .expect(200);
    let read = http.read_received(&id, &token, 1).await.expect(200);
    assert_eq!(read.body["answer"]["version"], 3);
}

#[tokio::test]
async fn expiry_is_recorded_at_the_deadline_without_a_request() {
    let server = Server::start().await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    let id = BENTO
        .connect(http, &token, Terms::new(10, 10), Sharing::ShareOnce)
        .await
        .id;
    let ask_by = server.clock.now() + TimeDelta::seconds(10);
    server.clock.advance(TimeDelta::seconds(11));

    // Observe the owner history on disk before any HTTP request can record the expiry.
    let conn = rusqlite::Connection::open(server.data.path().join("openangel.sqlite")).unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        loop {
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM history WHERE json_extract(event, '$.kind') = 'expired'",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            if count != 0 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    http.read_received(&id, &token, 1).await.expect(200);
    let history = http
        .owner(Method::GET, "/owner/history", Value::Null)
        .await
        .expect(200)
        .body;
    let expired: Vec<_> = history["entries"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|event| event["kind"] == "expired")
        .collect();
    assert_eq!(expired.len(), 1);
    assert_eq!(expired[0]["permission"], id);
    assert_eq!(expired[0]["at"], json!(ask_by));
    let read = history["entries"].as_array().unwrap().last().unwrap();
    assert_eq!(read["kind"], "read");
    assert_eq!(read["clientId"], BENTO.id);
    assert_eq!(read["permission"], id);
    assert_eq!(read["version"], Value::Null);
    assert_eq!(time(&read["at"]), server.clock.now());
}

#[tokio::test]
async fn a_history_page_with_an_unreadable_event_fails() {
    let server = Server::start().await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    request(http, &token).await;
    let corrupt_row = {
        let db = rusqlite::Connection::open(server.data.path().join("openangel.sqlite")).unwrap();
        db.execute("INSERT INTO history (event) VALUES ('broken JSON')", [])
            .unwrap();
        db.last_insert_rowid()
    };

    let later_request = request(http, &token).await;
    http.owner(Method::GET, "/owner/history", Value::Null)
        .await
        .problem(500);
    let later_page = http
        .owner(
            Method::GET,
            &format!("/owner/history?after={corrupt_row}"),
            Value::Null,
        )
        .await
        .expect(200);
    assert_eq!(later_page.body["entries"][0]["request"], later_request);
}
