use super::*;

#[tokio::test]
async fn background_logs_and_another_permission_page_keep_private_text_out() {
    let model = Listener::start().await;
    let data = scratch();
    let mut agent = Running::model(data.path(), &model.endpoint(), &[]).await;
    let private_note = "Confidential note about peppers.";
    let removed = "I love fiery lunches.";
    let held = "My preference is for food with lots of heat.";
    for text in ["Soup is fine.", private_note] {
        agent
            .http
            .owner(Method::POST, "/owner/notes", json!({"text":text}))
            .await
            .expect(201);
    }
    let token = BENTO.token(&agent.http).await;
    let request_id = field(
        &agent
            .http
            .ask(Some(&token), BENTO.ask_body(Terms::new(1, 10)))
            .await
            .expect(201)
            .body,
        "request",
    );
    let path = format!("{CONNECT}{request_id}");
    let (response, ()) = tokio::join!(agent.get(&path), async {
        let mut call = model.accept().await;
        let content =
            json!({"sentences":[{"text":FIRST,"notes":[1]},{"text":removed,"notes":[2]}]});
        call.send("200 OK", "", &completion("stop", &content.to_string()))
            .await
            .unwrap();
    });
    let markup = page(response, 200).await;
    let initial_log = agent.log(&request_id, "ready", "2 sentences").await;
    let response = agent
        .http
        .page(Method::POST, &path)
        .header(header::COOKIE, &agent.cookie)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(format!(
            "{}&decision=share&mode=current&keep=0",
            checked_preview(&markup)
        ))
        .send()
        .await
        .unwrap();
    let id = response.headers()[header::REFRESH]
        .to_str()
        .unwrap()
        .split_once("&permission=")
        .unwrap()
        .1;
    agent
        .http
        .read_with_request(id, &token, &request_id)
        .await
        .expect(200);
    agent.http.read_received(id, &token, 1).await.expect(200);
    agent
        .http
        .owner(
            Method::POST,
            "/owner/notes",
            json!({"text":"I like extra chili now."}),
        )
        .await
        .expect(201);
    tokio::time::sleep(Duration::from_millis(75)).await;
    let mut call = model.accept().await;
    let content = json!({"sentences":[{"text":held,"notes":[3]}]});
    call.send("200 OK", "", &completion("stop", &content.to_string()))
        .await
        .unwrap();
    let draft_log = agent.log(id, "ready", "1 sentences").await;
    let mut check = model.accept().await;
    let verdicts = json!({"verdicts":[{"sentence":1,"tells":true}]});
    check
        .send("200 OK", "", &completion("stop", &verdicts.to_string()))
        .await
        .unwrap();
    let check_log = within(agent.logs.recv()).await.unwrap();
    assert!(check_log.starts_with(&format!("check {id} tells ")));
    assert!(check_log.ends_with("s 1 sentences"));
    within(async {
        loop {
            if page(agent.get(&format!("/permissions/{id}")).await, 200)
                .await
                .contains(held)
            {
                break;
            }
        }
    })
    .await;
    let other = TIFFIN.token(&agent.http).await;
    let other = TIFFIN
        .connect(
            &agent.http,
            &other,
            Terms::new(60, 10),
            Sharing::KeepCurrent,
        )
        .await;
    let other_page = page(agent.get(&format!("/permissions/{}", other.id)).await, 200).await;
    for text in [private_note, removed, held] {
        for output in [&initial_log, &draft_log, &check_log, &other_page] {
            assert!(!output.contains(text));
        }
    }
}
