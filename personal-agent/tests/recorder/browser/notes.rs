use serde_json::{Value, json};

use super::*;

const REASON: &str = "A note is one line, with something in it and no more than 500 characters.";

pub(super) async fn keep(visit: &Visit, check: &str, text: &str) -> Response {
    let body = serde_urlencoded::to_string([("csrf", check), ("text", text)]).unwrap();
    visit.post("/notes", &body).await
}

#[tokio::test]
async fn home_keeps_a_note_once_with_the_form_check() {
    let visit = Visit::start(Script::new(&[])).await;
    let home = page(visit.get("/").await, 200).await;
    let before = stored(&visit).await.as_array().unwrap().len();
    visit
        .http()
        .owner(Method::POST, "/owner/notes", json!({"text":"Older note"}))
        .await
        .expect(201);
    let added = keep(&visit, csrf(&home), "  A <new> note  ").await;
    assert_eq!(added.status(), 303);
    assert_eq!(added.headers()[header::LOCATION], "/");
    assert_eq!(visit.post("/notes", "text=Refused").await.status(), 403);
    for _ in 0..2 {
        let home = page(visit.get("/").await, 200).await;
        let newest = "<li>A &lt;new&gt; note</li>";
        assert!(home.find(newest).unwrap() < home.find("<li>Older note</li>").unwrap());
        assert_eq!(home.matches(newest).count(), 1);
        assert!(!home.contains("Refused"));
    }
    assert_eq!(stored(&visit).await.as_array().unwrap().len(), before + 2);
}

#[tokio::test]
async fn home_checks_the_trimmed_note_in_code_points() {
    let visit = Visit::start(Script::new(&[])).await;
    let home = page(visit.get("/").await, 200).await;
    let before = stored(&visit).await;
    let check = csrf(&home);
    let mut invalid = vec!["   ".to_owned(), "😀".repeat(501)];
    for break_char in [
        '\r', '\n', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}',
    ] {
        invalid.push(format!("a{break_char}b"));
    }
    for text in invalid {
        let refused = page(keep(&visit, check, &text).await, 200).await;
        assert!(refused.contains(&format!("<p class=\"error\">{REASON}</p>")));
        assert_eq!(stored(&visit).await, before);
    }
    let limit = "😀".repeat(500);
    assert_eq!(
        keep(&visit, check, &format!("{limit}\n")).await.status(),
        303
    );
    let notes = stored(&visit).await;
    assert_eq!(
        notes.as_array().unwrap().len(),
        before.as_array().unwrap().len() + 1
    );
    assert_eq!(notes.as_array().unwrap().last().unwrap()["text"], limit);
}

async fn stored(visit: &Visit) -> Value {
    visit
        .http()
        .owner(Method::GET, "/owner/notes", Value::Null)
        .await
        .expect(200)
        .body["notes"]
        .clone()
}
