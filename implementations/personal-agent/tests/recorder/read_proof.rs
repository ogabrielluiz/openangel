use crate::support::*;
use chrono::TimeDelta;
use openangel_agent::ports::Clock;
use reqwest::Method;
use serde_json::{Value, json};

#[tokio::test]
async fn a_permission_requires_the_right_company_and_read_proof() {
    let server = Server::start().await;
    let http = &server.http;
    let bento = BENTO.token(http).await;
    let tiffin = TIFFIN.token(http).await;
    let ask = http
        .ask(Some(&bento), BENTO.ask_body(Terms::new(60, 10)))
        .await
        .expect(201);
    let handle = field(&ask.body, "request");
    assert_eq!(
        ask.body,
        json!({"request": handle, "decideBy": server.clock.now() + TimeDelta::minutes(15)})
    );
    let preview = http
        .owner(
            Method::GET,
            &format!("/owner/requests/{handle}"),
            Value::Null,
        )
        .await
        .expect(200);
    let mut expected = BENTO.ask_body(Terms::new(60, 10));
    expected["client"] = json!({"id": BENTO.id, "name": BENTO.name});
    expected["decideBy"] = ask.body["decideBy"].clone();
    assert_eq!(preview.body, expected);
    let other = request(http, &bento).await;
    let back = destination(
        http.decide(&handle, BENTO.share(Sharing::KeepCurrent))
            .await,
    );
    let id = permission_from(&back);
    assert_eq!(
        back.as_str(),
        format!(
            "{}?request={handle}&permission={id}",
            BENTO.return_address()
        )
    );
    let expected = http
        .read(&format!("unknown?request={handle}"), Some(&bento))
        .await
        .problem(404);
    for path in [
        id.clone(),
        format!("{id}?request={other}"),
        format!("{id}?received=0"),
        format!("{id}?request={handle}&received=0"),
        format!("{id}?request={handle}&request={handle}"),
    ] {
        same_problem(http.read(&path, Some(&bento)).await, &expected);
    }
    let first = format!("{id}?request={handle}");
    same_problem(http.read(&first, Some(&tiffin)).await, &expected);
    for path in [&first, &first, &format!("{id}?received=1")] {
        let read = http.read(path, Some(&bento)).await.expect(200);
        assert_eq!(read.body["answer"]["text"], BENTO.answer);
        assert_eq!(read.body["answer"]["version"], 1);
    }
    same_problem(http.read(&id, Some(&bento)).await, &expected);
    same_problem(http.read_with_request(&id, &bento, &other).await, &expected);
}

#[tokio::test]
async fn acknowledgments_only_advance_to_versions_already_sent() {
    let server = Server::start().await;
    let http = &server.http;
    let token = BENTO.token(http).await;
    let handle = request(http, &token).await;
    let id = permission_from(&destination(
        http.decide(&handle, BENTO.share(Sharing::KeepCurrent))
            .await,
    ));
    http.read_with_request(&id, &token, &handle)
        .await
        .expect(200);
    http.owner(
        Method::POST,
        &format!("/owner/answers/{id}"),
        json!({"text": "I like soup."}),
    )
    .await
    .expect(200);
    let no_query = http.read(&id, Some(&token)).await.problem(404);
    for invalid in ["0000000000", "1234567890", "%2B1", "-1", "1.0"] {
        same_problem(
            http.read(&format!("{id}?received={invalid}"), Some(&token))
                .await,
            &no_query,
        );
    }
    let giant = "999999999";
    for reported in ["2", giant, "2", "1", "99", "0"] {
        http.read(&format!("{id}?received={reported}"), Some(&token))
            .await
            .expect(200);
    }
    let reads: Vec<_> = http
        .history()
        .await
        .iter()
        .filter(|row| row["kind"] == "read")
        .map(|row| json!([row["version"], row["received"], row["highestReceived"]]))
        .collect();
    assert_eq!(
        reads,
        [
            json!([1, null, 0]),
            json!([2, 2, 0]),
            json!([2, 999999999, 0]),
            json!([2, 2, 2]),
            json!([2, 1, 2]),
            json!([2, 99, 2]),
            json!([2, 0, 2]),
        ]
    );
}
