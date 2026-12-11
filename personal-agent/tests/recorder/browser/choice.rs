use chrono::TimeDelta;
use serde_json::Value;

use super::*;

async fn request_path(visit: &Visit) -> (String, String, String) {
    let token = BENTO.token(visit.http()).await;
    let id = request(visit.http(), &token).await;
    let path = format!("{CONNECT}{id}");
    (token, id, path)
}

#[tokio::test]
async fn only_open_sharing_pages_ask_for_a_draft_and_keep_the_first() {
    let script = Script::new(&[FIRST, SECOND]);
    let visit = Visit::start(script.clone()).await;
    let (token, id, path) = request_path(&visit).await;
    assert_eq!(script.calls.load(Ordering::SeqCst), 0);
    let initial = page(visit.get(&path).await, 200).await;
    let query = format!("{path}?mode=current&keep=1");
    assert_eq!(page(visit.get(&query).await, 200).await, initial);
    assert_eq!(script.calls.load(Ordering::SeqCst), 1);
    assert!(initial.contains("value=\"once\" checked"));
    for i in 0..2 {
        assert!(
            initial
                .lines()
                .any(|line| line.contains(&format!("id=\"keep-{i}\""))
                    && line.ends_with(" checked>"))
        );
    }
    assert_eq!(
        visit
            .http()
            .owner(Method::GET, &format!("/owner/requests/{id}"), Value::Null)
            .await
            .status,
        200
    );
    let over = request(visit.http(), &token).await;
    visit.server.clock.advance(TimeDelta::minutes(15));
    assert!(
        page(visit.get(&format!("{CONNECT}{over}")).await, 404)
            .await
            .contains("There is nothing to decide here.")
    );
    assert_eq!(script.calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn legacy_requests_with_invisible_text_cannot_be_shown_or_decided() {
    for member in ["question", "purpose", "account"] {
        let mut visit = Visit::sign_in(
            Server::start_server(Script::new(&[FIRST]), Duration::from_secs(5)).await,
        )
        .await;
        let http = visit.http();
        let token = BENTO.token(http).await;
        let browser_request = request(http, &token).await;
        let scripted_request = request(http, &token).await;
        let path = format!("{CONNECT}{browser_request}");
        let shown = page(visit.get(&path).await, 200).await;
        let historical = BENTO
            .connect(http, &token, Terms::new(120, 120), Sharing::KeepCurrent)
            .await;
        let text = "Legacy\u{200b} text";
        {
            let database =
                rusqlite::Connection::open(visit.server.data.path().join("openangel.sqlite"))
                    .unwrap();
            for id in [&browser_request, &scripted_request, &historical.request] {
                assert_eq!(
                    database
                        .execute(
                            &format!("UPDATE requests SET {member} = ?1 WHERE id = ?2"),
                            [text, id],
                        )
                        .unwrap(),
                    1
                );
            }
            assert_eq!(database.execute(
                "UPDATE history SET event = json_set(event, ?1, ?2)
                 WHERE json_extract(event, '$.request') = ?3 AND json_extract(event, '$.kind') = 'requested'",
                [&format!("$.{member}"), text, &historical.request],
            ).unwrap(), 1);
        }
        mark_as_pre_upgrade(visit.server.data.path());
        visit.server.restart(Script::new(&[]), None).await;
        let visit = Visit::sign_in(visit.server).await;
        let http = visit.http();

        let screen = visit.get(&path).await;
        let screen_status = screen.status().as_u16();
        let screen_text = screen.text().await.unwrap();
        let home = page(visit.get("/").await, 200).await;
        let form = format!(
            "csrf={}&preview={}&decision=share&mode=once&keep=0",
            csrf(&home),
            preview_id(&shown),
        );
        let browser = visit.post(&path, &form).await;
        let scripted = http
            .decide(&scripted_request, BENTO.share(Sharing::ShareOnce))
            .await;
        assert_eq!(
            (screen_status, browser.status().as_u16(), scripted.status),
            (404, 404, 404),
            "{member}"
        );
        assert!(screen_text.contains("There is nothing to decide here."));
        assert!(!screen_text.contains(text));
        let permissions = http
            .owner(Method::GET, "/owner/permissions", Value::Null)
            .await
            .expect(200);
        let permissions = permissions.body["permissions"].as_array().unwrap();
        assert_eq!(permissions.len(), 1);
        assert_eq!(permissions[0]["id"], historical.id);
        assert_eq!(permissions[0][member], text);
        let history = http
            .owner(Method::GET, "/owner/history", Value::Null)
            .await
            .expect(200);
        assert!(
            history.body["entries"]
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| entry["request"] == historical.request
                    && entry["kind"] == "requested"
                    && entry[member] == text)
        );
    }
}

#[tokio::test]
async fn retiring_a_legacy_request_frees_the_last_open_slot_and_keeps_its_history() {
    let mut server = Server::start().await;
    let token = BENTO.token(&server.http).await;
    for _ in 0..4 {
        request(&server.http, &token).await;
    }
    let legacy = request(&server.http, &token).await;
    let body = BENTO.ask_body(Terms::new(60, 10));
    server
        .http
        .ask(Some(&token), body.clone())
        .await
        .problem(429);
    let account = "ana\u{200b}@mail.example";
    {
        let database =
            rusqlite::Connection::open(server.data.path().join("openangel.sqlite")).unwrap();
        assert_eq!(
            database
                .execute(
                    "UPDATE requests SET account = ?1 WHERE id = ?2",
                    [account, &legacy]
                )
                .unwrap(),
            1
        );
        assert_eq!(database.execute(
            "UPDATE history SET event = json_set(event, '$.account', ?1)
             WHERE json_extract(event, '$.request') = ?2 AND json_extract(event, '$.kind') = 'requested'",
            [account, &legacy],
        ).unwrap(), 1);
    }
    mark_as_pre_upgrade(server.data.path());
    server.restart(Script::new(&[]), None).await;

    server
        .http
        .ask(Some(&token), body.clone())
        .await
        .expect(201);
    server.http.ask(Some(&token), body).await.problem(429);
    let events: Vec<_> = server
        .http
        .history()
        .await
        .into_iter()
        .filter(|event| event["request"] == legacy)
        .collect();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["kind"], "requested");
    assert_eq!(events[0]["account"], account);
    assert_eq!(events[1]["kind"], "requestRetired");
    assert_eq!(events[1]["author"], "personalAgent");
    assert!(events[1]["permission"].is_null());
}

#[tokio::test]
async fn a_failed_draft_is_never_saved_and_retries_only_by_post() {
    let too_long = "a".repeat(1001);
    for lines in [
        vec![FIRST; 13],
        vec!["Soup.\nCurry."],
        vec!["I  like soup."],
        vec!["Soup\u{200b}."],
        vec![&too_long],
    ] {
        let script = Script::new(&lines);
        let visit = Visit::start(script.clone()).await;
        let (_, _, path) = request_path(&visit).await;
        let first = page(visit.get(&path).await, 200).await;
        for _ in 0..3 {
            let reply = visit.get(&path).await;
            assert!(!reply.headers().contains_key(header::REFRESH));
            let markup = page(reply, 200).await;
            assert!(markup.contains("Your agent could not write a draft."));
            assert_eq!(markup.matches("value=\"again\"").count(), 1);
            assert!(markup.contains(">Try again</button>"));
            assert!(!markup.contains("<fieldset class=\"opts\" disabled>"));
            assert!(!markup.contains("class=\"keep\""));
        }
        for decision in ["look", "again"] {
            let body = format!("csrf={}&decision={decision}", csrf(&first));
            let expected = if decision == "look" { 1 } else { 2 };
            page(visit.post(&path, &body).await, 200).await;
            assert_eq!(script.calls.load(Ordering::SeqCst), expected);
        }
    }
}

#[tokio::test]
async fn the_first_button_and_other_nondecisions_echo_the_posted_choices() {
    let visit = Visit::start(Script::new(&[FIRST, SECOND])).await;
    let (_, id, path) = request_path(&visit).await;
    let initial = page(visit.get(&path).await, 200).await;
    assert!(
        initial
            .split_once("<form class=\"page share\"")
            .unwrap()
            .1
            .split_once("<button")
            .unwrap()
            .1
            .starts_with(" class=\"guard\" name=\"decision\" value=\"look\"")
    );
    for decision in ["&decision=look", "", "&decision=unknown"] {
        let body = format!(
            "{}&mode=current&keep=1{decision}",
            checked_preview(&initial)
        );
        let markup = page(visit.post(&path, &body).await, 200).await;
        assert!(markup.contains("value=\"current\" checked"));
        assert!(
            markup
                .lines()
                .any(|line| line.contains("id=\"keep-1\"") && line.ends_with(" checked>"))
        );
        assert!(
            markup
                .lines()
                .any(|line| line.contains("id=\"keep-0\"") && !line.ends_with(" checked>"))
        );
        assert_eq!(
            visit
                .http()
                .owner(Method::GET, &format!("/owner/requests/{id}"), Value::Null)
                .await
                .status,
            200
        );
    }
}

#[tokio::test]
async fn share_requires_a_session_form_value_and_same_site_fetch() {
    let visit = Visit::start(Script::new(&[FIRST, SECOND])).await;
    let (_, _, path) = request_path(&visit).await;
    let initial = page(visit.get(&path).await, 200).await;
    let body = format!(
        "{}&decision=share&mode=once&keep=0",
        checked_preview(&initial)
    );
    let post = || {
        visit
            .http()
            .page(Method::POST, &path)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(body.clone())
    };
    let no_cookie = post().send().await.unwrap();
    let cross_site = post()
        .header(header::COOKIE, &visit.cookie)
        .header("sec-fetch-site", "cross-site")
        .send()
        .await
        .unwrap();
    let same_site = post()
        .header(header::COOKIE, &visit.cookie)
        .header("sec-fetch-site", "same-site")
        .send()
        .await
        .unwrap();
    let typed = post()
        .header(header::COOKIE, &visit.cookie)
        .header("sec-fetch-site", "none")
        .send()
        .await
        .unwrap();
    let wrong = visit
        .post(&path, "csrf=wrong&decision=share&mode=once&keep=0")
        .await;
    for response in [no_cookie, cross_site, same_site, typed, wrong] {
        assert!(page(response, 403).await.contains("Nothing changed."));
        assert_eq!(visit.get(&path).await.status(), 200);
    }
    let accepted = post()
        .header(header::COOKIE, &visit.cookie)
        .header("sec-fetch-site", "same-origin")
        .header(header::ORIGIN, "null")
        .send()
        .await
        .unwrap();
    assert_eq!(accepted.status(), 200);
    assert!(accepted.headers().contains_key(header::REFRESH));
}

#[tokio::test]
async fn sentence_indices_are_canonical_and_answer_order_is_from_the_draft() {
    let visit = Visit::start(Script::new(&[FIRST, SECOND])).await;
    let (token, id, path) = request_path(&visit).await;
    let markup = page(visit.get(&path).await, 200).await;
    let checked = checked_preview(&markup);
    for fields in [
        "mode=once&keep=0&keep=0",
        "mode=once&keep=2",
        "mode=once&keep=01",
        "mode=once&keep=%2B1",
        "mode=once&keep=%201",
        "keep=0",
    ] {
        let response = visit
            .post(&path, &format!("{checked}&decision=share&{fields}"))
            .await;
        assert_eq!(response.status(), 403, "{fields}");
        assert_eq!(visit.get(&path).await.status(), 200);
    }
    let response = visit
        .post(
            &path,
            &format!("{checked}&decision=share&mode=once&keep=1&keep=0"),
        )
        .await;
    let (_, permission) = destination(response, &id).await;
    let read = visit
        .http()
        .read_with_request(&permission.unwrap(), &token, &id)
        .await
        .expect(200);
    assert_eq!(read.body["answer"]["text"], format!("{FIRST} {SECOND}"));
}

#[tokio::test]
async fn a_decision_refreshes_to_the_company_with_only_the_expected_ids() {
    let visit = Visit::start(Script::new(&[FIRST, SECOND])).await;
    let (token, id, path) = request_path(&visit).await;
    let markup = page(visit.get(&path).await, 200).await;
    let csrf = csrf(&markup);
    let share = format!(
        "{}&decision=share&mode=once&keep=0",
        checked_preview(&markup)
    );
    let (_, permission) = destination(visit.post(&path, &share).await, &id).await;
    let read = visit
        .http()
        .read_with_request(&permission.unwrap(), &token, &id)
        .await
        .expect(200);
    assert_eq!(read.body["answer"]["text"], FIRST);
    assert!(!read.raw.contains(SECOND));

    let decline = request(visit.http(), &token).await;
    let path = format!("{CONNECT}{decline}");
    let (_, permission) = destination(
        visit
            .post(
                &path,
                &format!("csrf={csrf}&decision=none&mode=bogus&keep=99"),
            )
            .await,
        &decline,
    )
    .await;
    assert!(permission.is_none());
    assert_eq!(visit.get(&path).await.status(), 404);
    assert_eq!(
        visit
            .http()
            .owner(Method::GET, "/owner/permissions", Value::Null)
            .await
            .body["permissions"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn duplicate_late_and_unknown_decisions_have_the_same_page() {
    let visit = Visit::start(Script::new(&[FIRST, SECOND])).await;
    let (token, id, path) = request_path(&visit).await;
    let markup = page(visit.get(&path).await, 200).await;
    let post = format!("csrf={}&decision=none", csrf(&markup));
    destination(visit.post(&path, &post).await, &id).await;
    let duplicate = page(visit.post(&path, &post).await, 404).await;
    let late = format!("{CONNECT}{}", request(visit.http(), &token).await);
    page(visit.get(&late).await, 200).await;
    visit.server.clock.advance(TimeDelta::minutes(15));
    assert_eq!(page(visit.post(&late, &post).await, 404).await, duplicate);
    assert_eq!(
        page(visit.post(&format!("{CONNECT}unknown"), &post).await, 404).await,
        duplicate
    );
    assert_eq!(page(visit.get(&late).await, 404).await, duplicate);
}

#[tokio::test]
async fn an_empty_selection_or_draft_gives_no_permission() {
    for lines in [&[FIRST, SECOND][..], &[][..]] {
        let visit = Visit::start(Script::new(lines)).await;
        let (_, _, path) = request_path(&visit).await;
        let markup = page(visit.get(&path).await, 200).await;
        if lines.is_empty() {
            assert!(markup.contains("Your agent has nothing to say to this question."));
        }
        let post = format!("{}&decision=share&mode=once", checked_preview(&markup));
        let reply = visit.post(&path, &post).await;
        assert!(!reply.headers().contains_key(header::REFRESH));
        assert!(page(reply, 200).await.contains("Nothing"));
        assert_eq!(
            visit
                .http()
                .owner(Method::GET, "/owner/permissions", Value::Null)
                .await
                .body["permissions"],
            serde_json::json!([])
        );
    }
}

pub(super) async fn destination(response: Response, id: &str) -> (String, Option<String>) {
    assert_eq!(response.status(), 200);
    assert!(!response.headers().contains_key(header::LOCATION));
    let address = response.headers()[header::REFRESH]
        .to_str()
        .unwrap()
        .strip_prefix("0; url=")
        .unwrap()
        .to_owned();
    let url = url::Url::parse(&address).unwrap();
    assert_eq!(address.split('?').next().unwrap(), BENTO.return_address());
    let pairs: Vec<_> = url.query_pairs().collect();
    assert_eq!(pairs[0], ("request".into(), id.into()));
    assert!(pairs.len() <= 2);
    if let Some((key, _)) = pairs.get(1) {
        assert_eq!(key, "permission");
    }
    let body = page(response, 200).await;
    assert!(body.contains(&format!(
        "href=\"{}\">Continue",
        address.replace('&', "&amp;")
    )));
    (address, pairs.get(1).map(|(_, v)| v.to_string()))
}
