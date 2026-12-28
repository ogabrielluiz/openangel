use super::*;

pub(super) const LATER: &str = "These days I prefer soups and sandwiches for weekday lunches.";
pub(super) const NEXT: &str = "I now like fresh salads for lunch.";
pub(super) const COAT: &str = "My coat is black.";

pub(super) const STAYS_OUT: &str = "Your agent will not use that text from now on.";

pub(super) async fn reply(call: &mut Call, answer: Value) {
    call.send("200 OK", "", &completion("stop", &answer.to_string()))
        .await
        .unwrap();
}

pub(super) async fn draft(call: &mut Call, text: &str, notes: &[i64]) {
    reply(call, json!({"sentences":[{"text":text,"notes":notes}]})).await;
}

pub(super) fn check_prompt(call: &Call, excluded: &[&str], new: &str) {
    assert_eq!(call.body["response_format"]["json_schema"]["name"], "check");
    assert_eq!(
        call.body["messages"][1]["content"].as_str().unwrap(),
        format!(
            "Removed sentences:\n- {}\nNew sentences:\n1. {new}",
            excluded.join("\n- ")
        ),
    );
}

pub(super) async fn add(visit: &Visit, text: &str) {
    visit
        .http()
        .owner(Method::POST, "/owner/notes", json!({"text":text}))
        .await
        .expect(201);
}

pub(super) async fn share(visit: &Visit, model: &Listener, token: &str) -> (String, String) {
    share_draft(visit, model, token, "keep=0", [vec![1], vec![2]]).await
}

/// What a browser posts while the box is ticked.
pub(super) const SEEN_FIRST: &str = "mode=current&see-first=no&see-first=yes";

pub(super) async fn start_seen_first(model: &Listener) -> (Visit, String, String) {
    start(model, SEEN_FIRST).await
}

/// Both sentences are shared, and the next text is due.
pub(super) async fn start(model: &Listener, choice: &str) -> (Visit, String, String) {
    let visit = visit(model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) = share_as(
        &visit,
        model,
        &token,
        choice,
        "keep=0&keep=1",
        [vec![1], vec![2]],
    )
    .await;
    due(&visit, &id, &request, &token).await;
    (visit, token, id)
}

/// The agent writes one sentence from one new note. Only the person's choice holds it back.
pub(super) async fn write(model: &Listener, text: &str, note: i64) {
    reply(
        &mut model.accept().await,
        json!({"sentences":[{"text":text,"notes":[note]}]}),
    )
    .await;
}

pub(super) async fn share_draft(
    visit: &Visit,
    model: &Listener,
    token: &str,
    selection: &str,
    citations: [Vec<i64>; 2],
) -> (String, String) {
    share_as(visit, model, token, UNSEEN, selection, citations).await
}

pub(super) async fn share_as(
    visit: &Visit,
    model: &Listener,
    token: &str,
    choice: &str,
    selection: &str,
    citations: [Vec<i64>; 2],
) -> (String, String) {
    let (asked, ()) = tokio::join!(Asked::open(visit, &BENTO, token), async {
        let mut call = model.accept().await;
        reply(
            &mut call,
            json!({"sentences":[
                {"text":FIRST,"notes":citations[0]},
                {"text":SECOND,"notes":citations[1]}
            ]}),
        )
        .await;
    });
    let permission = asked.approve_as(visit, choice, selection).await;
    (permission, asked.request)
}

pub(super) async fn held_page(visit: &Visit, path: &str) -> Response {
    within(async {
        loop {
            let response = visit.get(path).await;
            if response.status() == 200 {
                let markup = response.text().await.unwrap();
                if markup.contains("Waiting for you") {
                    return visit.get(path).await;
                }
            }
            tokio::task::yield_now().await;
        }
    })
    .await
}

/// The agent has its draft, and neither sends it nor asks about it.
pub(super) async fn nothing_comes_of_it(
    visit: &Visit,
    model: &Listener,
    id: &str,
    token: &str,
    version: u32,
) {
    no_later_call(model).await;
    let answer = current(visit, id, token, version).await;
    assert_eq!(answer["version"], version, "{answer}");
    let shown = page(visit.get(&format!("/permissions/{id}")).await, 200).await;
    assert!(!shown.contains("Waiting for you"));
}

/// Presses Send on a page whose text no longer waits.
pub(super) async fn send_too_late(visit: &Visit, path: &str, markup: &str) -> Response {
    let response = press(visit, path, markup, "send").await;
    assert_eq!(response.status(), 200);
    response
}

pub(super) async fn current(visit: &Visit, id: &str, token: &str, received: u32) -> Value {
    within(visit.http().read_received(id, token, received))
        .await
        .expect(200)
        .body["answer"]
        .clone()
}

/// Bento reads a version, and says at its next read that the version arrived.
pub(super) async fn receive(visit: &Visit, id: &str, token: &str, version: u32) {
    for received in [version - 1, version] {
        let answer = current(visit, id, token, received).await;
        assert_eq!(answer["version"], version);
    }
}

/// The person sets the answer aside.
pub(super) async fn set_aside(visit: &Visit, id: &str) {
    let answer = format!("/owner/answers/{id}");
    let aside = visit.http().owner(Method::DELETE, &answer, Value::Null);
    aside.await.expect(204);
}

/// The person types an answer, and it arrives.
pub(super) async fn type_text(visit: &Visit, id: &str, token: &str, text: &str) {
    let path = format!("/owner/answers/{id}");
    let typed = visit
        .http()
        .owner(Method::POST, &path, json!({"text": text}));
    let version = typed.await.expect(200).body["version"].as_u64().unwrap();
    receive(visit, id, token, version as u32).await;
}

pub(super) async fn due(visit: &Visit, id: &str, request: &str, token: &str) {
    visit
        .http()
        .read_with_request(id, token, request)
        .await
        .expect(200);
    current(visit, id, token, 1).await;
    visit.server.clock.advance(TimeDelta::seconds(60));
}

pub(super) async fn written(visit: &Visit, id: &str, version: u64) -> Value {
    within(async {
        loop {
            let versions = visit
                .http()
                .owner(Method::GET, &format!("/owner/answers/{id}"), Value::Null)
                .await
                .expect(200)
                .body["versions"]
                .clone();
            if let Some(item) = versions
                .as_array()
                .unwrap()
                .iter()
                .find(|item| item["version"] == version)
            {
                return item.clone();
            }
            tokio::task::yield_now().await;
        }
    })
    .await
}

pub(super) async fn assert_blocked(visit: &Visit, id: &str) {
    within(async {
        loop {
            for entry in visit.http().history().await {
                if entry["permission"] == id {
                    assert_ne!(
                        entry["author"], "personalAgent",
                        "wall 2 released a text the check flagged"
                    );
                    if entry["kind"] == "held" {
                        return;
                    }
                }
            }
        }
    })
    .await;
}

pub(super) fn numbers(call: &Call) -> Vec<i64> {
    call.body["messages"][1]["content"]
        .as_str()
        .unwrap()
        .lines()
        .filter_map(|line| line.split_once(". ")?.0.parse().ok())
        .collect()
}

pub(super) async fn no_later_call(model: &Listener) {
    if let Ok(call) = tokio::time::timeout(Duration::from_millis(700), model.accept()).await {
        panic!("unexpected model call with notes {:?}", numbers(&call));
    }
}

pub(super) async fn clear(model: &Listener) {
    let mut check = model.accept().await;
    assert_eq!(
        check.body["response_format"]["json_schema"]["name"],
        "check"
    );
    reply(
        &mut check,
        json!({"verdicts":[{"sentence":1,"tells":false}]}),
    )
    .await;
}

/// Opens the page of a new request, whose draft has these sentences from these notes. `removed` is
/// what the check has to look for. Without it, there is no check.
pub(super) async fn ask(
    visit: &Visit,
    model: &Listener,
    token: &str,
    given: &[i64],
    sentences: &[(&str, i64)],
    removed: &[&str],
) -> Asked {
    ask_other(&BENTO, visit, model, token, given, sentences, removed).await
}

pub(super) async fn ask_other(
    question: &Fixture,
    visit: &Visit,
    model: &Listener,
    token: &str,
    given: &[i64],
    sentences: &[(&str, i64)],
    removed: &[&str],
) -> Asked {
    let (asked, ()) = tokio::join!(
        Asked::open(visit, question, token),
        write_draft(model, given, sentences, removed)
    );
    let first = format!("<span class=\"out-0\">{}", sentences[0].0);
    assert!(asked.markup.contains(&first));
    asked
}

pub(super) async fn write_draft(
    model: &Listener,
    given: &[i64],
    sentences: &[(&str, i64)],
    removed: &[&str],
) {
    let mut call = model.accept().await;
    assert_eq!(numbers(&call), given);
    let written = sentences.iter();
    let written = written.map(|(text, note)| json!({"text": text, "notes": [note]}));
    reply(&mut call, json!({"sentences": written.collect::<Vec<_>>()})).await;
    if removed.is_empty() {
        return;
    }
    let mut check = model.accept().await;
    let lines = sentences.iter().enumerate();
    let lines: Vec<_> = lines
        .map(|(line, (text, _))| match line {
            0 => (*text).to_owned(),
            _ => format!("{}. {text}", line + 1),
        })
        .collect();
    check_prompt(&check, removed, &lines.join("\n"));
    let verdicts = (1..=sentences.len()).map(|line| json!({"sentence": line, "tells": false}));
    reply(
        &mut check,
        json!({"verdicts": verdicts.collect::<Vec<_>>()}),
    )
    .await;
}
