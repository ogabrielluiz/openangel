use crate::support::*;
use reqwest::Method;
use serde_json::Value;

#[tokio::test]
async fn openangel_successes_and_errors_are_not_cached() {
    let server = Server::start().await;
    let http = &server.http;
    let secret = BENTO.register(http).await;
    let reply = http.token(BENTO.id, &secret).await.expect(200);
    let token = field(&reply.body, "access_token");
    let request = http
        .ask(Some(&token), BENTO.ask_body(Terms::new(60, 10)))
        .await
        .expect(201);
    let handle = field(&request.body, "request");
    assert_eq!(
        request.response["headers"]["content-type"],
        "application/json"
    );
    let id = permission_from(&destination(
        http.decide(&handle, BENTO.share(Sharing::KeepCurrent))
            .await,
    ));
    for response in [
        http.owner(Method::DELETE, &format!("/owner/answers/{id}"), Value::Null)
            .await
            .expect(204),
        http.owner(
            Method::DELETE,
            &format!("/owner/permissions/{id}"),
            Value::Null,
        )
        .await
        .expect(204),
        http.owner(Method::GET, "/missing", Value::Null)
            .await
            .problem(404),
        http.send(Method::GET, "/owner/notes", None, Value::Null)
            .await
            .problem(401),
        reply,
        request,
        http.read_with_request(&id, &token, &handle)
            .await
            .expect(200),
        http.token(BENTO.id, "wrong")
            .await
            .token_error(401, "invalid_client"),
        http.ask(None, BENTO.ask_body(Terms::new(60, 10)))
            .await
            .problem(401),
        http.ask(Some("unknown"), BENTO.ask_body(Terms::new(60, 10)))
            .await
            .problem(401),
        http.read(&id, None).await.problem(401),
        http.read(&id, Some(&token)).await.problem(404),
        http.send(Method::GET, "/openangel/token", None, Value::Null)
            .await
            .problem(405),
        http.send(Method::GET, "/openangel/permissions", None, Value::Null)
            .await
            .problem(405),
        http.send(
            Method::POST,
            &format!("/openangel/permissions/{id}"),
            None,
            Value::Null,
        )
        .await
        .problem(405),
        http.send(
            Method::GET,
            &format!("/openangel/connect/{handle}"),
            None,
            Value::Null,
        )
        .await
        .expect(303),
    ] {
        assert_eq!(response.response["headers"]["cache-control"], "no-store");
    }
}
