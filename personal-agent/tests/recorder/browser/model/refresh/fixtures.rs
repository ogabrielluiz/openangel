use super::*;

pub(super) const LATER: &str = "These days I prefer soups and sandwiches for weekday lunches.";
pub(super) const NEXT: &str = "I now like fresh salads for lunch.";

pub(super) async fn reply(call: &mut Call, answer: Value) {
    call.send("200 OK", "", &completion("stop", &answer.to_string()))
        .await
        .unwrap();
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

pub(super) async fn share_draft(
    visit: &Visit,
    model: &Listener,
    token: &str,
    selection: &str,
    citations: [Vec<i64>; 2],
) -> (String, String) {
    let request = request(visit.http(), token).await;
    let path = format!("{CONNECT}{request}");
    let (page, ()) = tokio::join!(visit.get(&path), async {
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
    let markup = super::page(page, 200).await;
    let result = visit
        .post(
            &path,
            &format!(
                "{}&decision=share&mode=current&{selection}",
                checked_preview(&markup)
            ),
        )
        .await;
    let id = result.headers()[header::REFRESH]
        .to_str()
        .unwrap()
        .split_once("&permission=")
        .unwrap()
        .1
        .to_owned();
    (id, request)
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

pub(super) fn held_id(markup: &str) -> &str {
    markup
        .split_once("name=\"text\" value=\"")
        .unwrap()
        .1
        .split('"')
        .next()
        .unwrap()
}

pub(super) async fn decide(visit: &Visit, path: &str, markup: &str, action: &str) {
    let response = visit
        .post(
            &format!("{path}/held"),
            &format!(
                "csrf={}&text={}&held={action}",
                csrf(markup),
                held_id(markup)
            ),
        )
        .await;
    assert_eq!(response.status(), 303);
}

pub(super) async fn current(visit: &Visit, id: &str, token: &str, received: u32) -> Value {
    within(visit.http().read_received(id, token, received))
        .await
        .expect(200)
        .body["answer"]
        .clone()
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
