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
    assert!(initial.contains("name=\"see-first\" value=\"yes\" checked>"));
    for (decision, see_first, box_state) in [
        ("&decision=look", "&see-first=no&see-first=yes", " checked>"),
        ("&decision=look", "&see-first=no", ">"),
        ("", "", " checked>"),
        ("&decision=unknown", "&see-first=no", ">"),
    ] {
        let body = format!(
            "{}&mode=current{see_first}&keep=1{decision}",
            checked_preview(&initial)
        );
        let markup = page(visit.post(&path, &body).await, 200).await;
        assert!(markup.contains("value=\"current\" checked"));
        assert!(markup.contains(&format!("name=\"see-first\" value=\"yes\"{box_state}")));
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
async fn only_a_cleared_box_lets_texts_go_out_unseen() {
    const SEEN: &str = "You see each new text before Bento can read it.";
    const UNSEEN: &str = "Bento can read a new text before you have seen it.";
    let visit = Visit::start(Script::new(&[FIRST])).await;
    let token = BENTO.token(visit.http()).await;
    for (choice, mode, shown) in [
        ("mode=once", "shareOnce", None),
        ("mode=once&see-first=no", "shareOnce", None),
        ("mode=current", "keepCurrent", Some(SEEN)),
        (
            "mode=current&see-first=no&see-first=yes",
            "keepCurrent",
            Some(SEEN),
        ),
        ("mode=current&see-first=yes", "keepCurrent", Some(SEEN)),
        ("mode=current&see-first=maybe", "keepCurrent", Some(SEEN)),
        (
            "mode=current&see-first=no&see-first=no",
            "keepCurrent",
            Some(SEEN),
        ),
        (
            "mode=current&see-first=no",
            "keepCurrentUnseen",
            Some(UNSEEN),
        ),
    ] {
        let id = request(visit.http(), &token).await;
        let path = format!("{CONNECT}{id}");
        let markup = page(visit.get(&path).await, 200).await;
        let body = format!(
            "{}&decision=share&{choice}&keep=0",
            checked_preview(&markup)
        );
        let (_, permission) = destination(visit.post(&path, &body).await, &id).await;
        let permission = permission.unwrap();
        let details = page(visit.get(&format!("/permissions/{permission}")).await, 200).await;
        for text in [SEEN, UNSEEN] {
            assert_eq!(details.contains(text), shown == Some(text), "{choice}");
        }
        let listed = visit
            .http()
            .owner(Method::GET, "/owner/permissions", Value::Null)
            .await
            .expect(200);
        let listed = listed.body["permissions"].as_array().unwrap().clone();
        let listed = listed.iter().find(|item| item["id"] == permission).unwrap();
        assert_eq!(listed["mode"], mode, "{choice}");
        let history = visit.http().history().await;
        let shared = history
            .iter()
            .find(|row| row["kind"] == "shared" && row["permission"] == permission)
            .unwrap();
        assert_eq!(shared["mode"], mode, "{choice}");
        // Leave room below the limit on open requests and a fresh first read window.
        visit
            .http()
            .read_with_request(&permission, &token, &id)
            .await
            .expect(200);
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
    let agent = response.url().origin().ascii_serialization();
    let address = response.headers()[header::REFRESH]
        .to_str()
        .unwrap()
        .strip_prefix("0; url=")
        .unwrap()
        .to_owned();
    let url = url::Url::parse(&address).unwrap();
    assert_eq!(address.split('?').next().unwrap(), BENTO.return_address());
    let pairs: Vec<_> = url.query_pairs().collect();
    assert_eq!(pairs[0], ("iss".into(), agent.into()));
    assert_eq!(pairs[1], ("request".into(), id.into()));
    assert!(pairs.len() <= 3);
    if let Some((key, _)) = pairs.get(2) {
        assert_eq!(key, "permission");
    }
    let body = page(response, 200).await;
    assert!(body.contains(&format!(
        "href=\"{}\">Continue",
        address.replace('&', "&amp;")
    )));
    (address, pairs.get(2).map(|(_, v)| v.to_string()))
}
