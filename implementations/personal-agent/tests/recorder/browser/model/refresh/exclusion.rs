use super::*;

const COUSCOUS: &str = "For weekday lunches, I like couscous.";
const FALAFEL: &str = "For weekday lunches, I like falafel.";
const DUMPLINGS: &str = "For weekday lunches, I like dumplings.";
const COMBINED: &str = "For weekday lunches, I like couscous, falafel, and dumplings.";
const ALLOWED: &str = "For weekday lunches, I like couscous and dumplings.";
const PARAPHRASE: &str = "For lunch, I like crisp fritters made from ground chickpeas.";

async fn combined(visit: &Visit, model: &Listener, token: &str) -> (String, String, String) {
    for text in [COUSCOUS, FALAFEL, DUMPLINGS] {
        add(visit, text).await;
    }
    let id = request(visit.http(), token).await;
    let path = format!("{CONNECT}{id}");
    let (response, ()) = tokio::join!(visit.get(&path), async {
        let mut call = model.accept().await;
        assert_eq!(numbers(&call), [1, 2, 3, 4, 5]);
        draft(&mut call, COMBINED, &[3, 4, 5]).await;
    });
    let markup = page(response, 200).await;
    assert!(markup.contains(COMBINED));
    assert!(
        markup.contains(FALAFEL),
        "no separate source-note choice for falafel"
    );
    (id, path, markup)
}

async fn draft(call: &mut Call, text: &str, notes: &[i64]) {
    reply(call, json!({"sentences":[{"text":text,"notes":notes}]})).await;
}

async fn restart(visit: &mut Visit, gateway: &Listener) {
    let model = Arc::new(
        ModelDrafter::new(
            gateway.endpoint().parse().unwrap(),
            "fixture-model".into(),
            None,
            DraftEffort::Low,
        )
        .unwrap(),
    );
    visit.server.restart(model.clone(), Some(model)).await;
}

fn redraft(markup: &str, exclude: &str) -> String {
    format!(
        "{}&decision=redraft&exclude={exclude}&{UNSEEN}&keep=0",
        checked_preview(markup)
    )
}

fn approve(markup: &str) -> String {
    format!("{}&decision=share&{UNSEEN}&keep=0", checked_preview(markup))
}

fn check_prompt(call: &Call, excluded: &[&str], new: &str) {
    assert_eq!(call.body["response_format"]["json_schema"]["name"], "check");
    assert_eq!(
        call.body["messages"][1]["content"].as_str().unwrap(),
        format!(
            "Removed sentences:\n- {}\nNew sentences:\n1. {new}",
            excluded.join("\n- ")
        ),
    );
}

#[tokio::test]
async fn the_owner_can_exclude_one_source_of_a_combined_answer() {
    let model = Listener::start().await;
    let mut visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, path, original) = combined(&visit, &model, &token).await;
    add(&visit, "Sometimes I want chickpea fritters with herbs.").await;
    for bad in ["0", "04", "4&exclude=4", "4&exclude=6", "6", "999"] {
        assert_eq!(
            visit.post(&path, &redraft(&original, bad)).await.status(),
            403,
            "{bad}"
        );
    }
    assert_eq!(
        visit
            .post(&path, &format!("{}&exclude=4", approve(&original)))
            .await
            .status(),
        403
    );
    assert_eq!(page(visit.get(&path).await, 200).await, original);

    let form = redraft(&original, "4");
    let started = visit.post(&path, &form).await;
    assert_eq!(started.headers()[header::REFRESH], "2");
    let pending = page(started, 200).await;
    assert!(!pending.contains(COMBINED));
    assert!(!pending.contains("name=\"preview\""));
    assert!(pending.contains(FALAFEL));
    assert_eq!(visit.post(&path, &approve(&original)).await.status(), 403);
    assert_eq!(visit.post(&path, &form).await.status(), 403);
    let mut call = model.accept().await;
    assert_eq!(numbers(&call), [1, 2, 3, 5]);
    draft(&mut call, ALLOWED, &[3, 5]).await;
    let mut check = model.accept().await;
    check_prompt(&check, &[FALAFEL], ALLOWED);
    assert!(
        visit
            .http()
            .history()
            .await
            .iter()
            .all(|row| row["kind"] == "requested")
    );
    reply(
        &mut check,
        json!({"verdicts":[{"sentence":1,"tells":false}]}),
    )
    .await;

    let revised = page(visit.get(&path).await, 200).await;
    assert_ne!(preview_id(&revised), preview_id(&original));
    assert!(revised.contains(&format!("<span class=\"out-0\">{ALLOWED}</span>")));
    assert!(revised.contains("name=\"mode\" value=\"current\" checked"));
    assert!(revised.contains("name=\"see-first\" value=\"yes\">"));
    assert_eq!(visit.post(&path, &approve(&original)).await.status(), 403);
    let share = approve(&revised);
    let (_, permission) =
        super::super::super::choice::destination(visit.post(&path, &share).await, &id).await;
    let permission = permission.unwrap();
    assert_eq!(visit.post(&path, &share).await.status(), 404);
    let first = visit
        .http()
        .read_with_request(&permission, &token, &id)
        .await
        .expect(200);
    assert_eq!(first.body["answer"]["text"], ALLOWED);
    assert_eq!(first.body["answer"]["version"], 1);
    assert!(!first.raw.contains(FALAFEL));

    restart(&mut visit, &model).await;
    due(&visit, &permission, &id, &token).await;
    let mut later = model.accept().await;
    assert_eq!(numbers(&later), [1, 2, 3, 5, 6]);
    draft(&mut later, PARAPHRASE, &[6]).await;
    let mut check = model.accept().await;
    check_prompt(&check, &[FALAFEL], PARAPHRASE);
    reply(
        &mut check,
        json!({"verdicts":[{"sentence":1,"tells":true}]}),
    )
    .await;
    assert_blocked(&visit, &permission).await;
    assert_eq!(
        current(&visit, &permission, &token, 1).await["text"],
        ALLOWED
    );
    let permission_path = format!("/permissions/{permission}");
    let held = page(held_page(&visit, &permission_path).await, 200).await;
    assert!(held.contains(FALAFEL));
    decide(&visit, &permission_path, &held, "drop").await;

    add(&visit, NEXT).await;
    let mut later = model.accept().await;
    assert_eq!(numbers(&later), [1, 2, 3, 5, 6, 7]);
    draft(&mut later, NEXT, &[7]).await;
    let mut check = model.accept().await;
    check_prompt(&check, &[FALAFEL], NEXT);
    reply(
        &mut check,
        json!({"verdicts":[{"sentence":1,"tells":false}]}),
    )
    .await;
    assert_eq!(
        written(&visit, &permission, 2).await["author"],
        "personalAgent"
    );
    assert_eq!(current(&visit, &permission, &token, 1).await["text"], NEXT);
}

#[tokio::test]
async fn a_legacy_preview_preserves_note_and_sentence_exclusions_across_restart() {
    let model = Listener::start().await;
    let mut visit = visit(&model, Duration::from_secs(2)).await;
    let private = format!("<script>{}</script>\nMore text.", "x".repeat(1000));
    add(&visit, &private).await;
    let token = BENTO.token(visit.http()).await;
    let id = request(visit.http(), &token).await;
    let path = format!("{CONNECT}{id}");
    let database =
        rusqlite::Connection::open(visit.server.data.path().join("openangel.sqlite")).unwrap();
    database
        .execute(
            "INSERT INTO drafts (request_id, draft) VALUES (?1, ?2)",
            rusqlite::params![
                id,
                json!({"written_from":[1,2,3], "sentences":[
                    {"text": FIRST, "notes":[1]}, {"text": SECOND, "notes":[2]}
                ]})
                .to_string()
            ],
        )
        .unwrap();
    drop(database);
    let original = page(visit.get(&path).await, 200).await;
    assert!(original.contains(FIRST));
    assert!(original.contains(SECOND));
    assert!(original.contains("&lt;script&gt;"));
    assert!(!original.contains("<script>"));
    model.no_call().await;

    let pending = visit.post(&path, &redraft(&original, "3")).await;
    assert_eq!(pending.headers()[header::REFRESH], "2");
    let mut interrupted = model.accept().await;
    assert_eq!(numbers(&interrupted), [1]);
    add(&visit, NEXT).await;
    restart(&mut visit, &model).await;
    interrupted.closed().await;
    let (response, ()) = tokio::join!(visit.get(&path), async {
        let mut resumed = model.accept().await;
        assert_eq!(numbers(&resumed), [1]);
        draft(&mut resumed, FIRST, &[1]).await;
        let mut check = model.accept().await;
        check_prompt(&check, &[SECOND, &private], FIRST);
        reply(
            &mut check,
            json!({"verdicts":[{"sentence":1,"tells":false}]}),
        )
        .await;
    });
    let markup = page(response, 200).await;
    assert!(markup.contains("&lt;script&gt;"));
    assert!(!markup.contains("<script>"));
    assert_eq!(visit.post(&path, &approve(&original)).await.status(), 403);
    let (_, permission) =
        super::super::super::choice::destination(visit.post(&path, &approve(&markup)).await, &id)
            .await;
    let details = page(
        visit
            .get(&format!("/permissions/{}", permission.unwrap()))
            .await,
        200,
    )
    .await;
    assert!(details.contains("&lt;script&gt;"));
    assert!(details.contains(SECOND));
    assert!(!details.contains("<script>"));
}

#[tokio::test]
async fn an_incomplete_or_failed_check_keeps_the_replacement_private_until_retry() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (_, path, original) = combined(&visit, &model, &token).await;
    let mut form = redraft(&original, "4");
    for outcome in [
        Some(json!({"verdicts":[]})),
        Some(json!({"verdicts":[{"sentence":1,"tells":true}]})),
        None,
    ] {
        let (response, ()) = tokio::join!(visit.post(&path, &form), async {
            let mut call = model.accept().await;
            assert_eq!(numbers(&call), [1, 2, 3, 5]);
            draft(&mut call, ALLOWED, &[3, 5]).await;
            let mut check = model.accept().await;
            check_prompt(&check, &[FALAFEL], ALLOWED);
            if let Some(outcome) = outcome {
                reply(&mut check, outcome).await;
            } else {
                check.send("503 Unavailable", "", "{}").await.unwrap();
            }
        });
        let failed = page(response, 200).await;
        assert!(failed.contains("could not write a draft that leaves out those preferences"));
        assert!(failed.contains(FALAFEL));
        assert!(!failed.contains(ALLOWED));
        assert!(!failed.contains("name=\"preview\""));
        assert_eq!(visit.post(&path, &approve(&original)).await.status(), 403);
        assert_eq!(page(visit.get(&path).await, 200).await, failed);
        form = format!("csrf={}&decision=again", csrf(&failed));
    }
    let (response, ()) = tokio::join!(visit.post(&path, &form), async {
        let mut call = model.accept().await;
        assert_eq!(numbers(&call), [1, 2, 3, 5]);
        draft(&mut call, ALLOWED, &[3, 5]).await;
        clear(&model).await;
    });
    let ready = page(response, 200).await;
    assert!(ready.contains(ALLOWED));
    assert!(ready.contains("name=\"mode\" value=\"current\" checked"));
    model.no_call().await;
}

#[tokio::test]
async fn excluding_every_source_has_no_model_call_or_shareable_text() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (_, path, original) = combined(&visit, &model, &token).await;
    let form = redraft(&original, "1&exclude=2&exclude=3&exclude=4&exclude=5");
    let empty = page(visit.post(&path, &form).await, 200).await;
    assert!(empty.contains("There is nothing to share."));
    assert!(!empty.contains(COMBINED));
    assert_eq!(visit.post(&path, &approve(&empty)).await.status(), 403);
    assert_eq!(visit.post(&path, &approve(&original)).await.status(), 403);
    assert!(
        visit
            .http()
            .history()
            .await
            .iter()
            .all(|row| row["kind"] == "requested")
    );
    model.no_call().await;
}

#[tokio::test]
async fn declining_a_redraft_during_its_check_discards_the_work() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, path, original) = combined(&visit, &model, &token).await;
    let response = visit.post(&path, &redraft(&original, "4")).await;
    let pending = page(response, 200).await;
    draft(&mut model.accept().await, ALLOWED, &[3, 5]).await;
    let mut check = model.accept().await;
    check_prompt(&check, &[FALAFEL], ALLOWED);
    let response = visit
        .post(&path, &format!("csrf={}&decision=none", csrf(&pending)))
        .await;
    let (_, permission) = super::super::super::choice::destination(response, &id).await;
    assert!(permission.is_none());
    check.closed().await;
    assert_eq!(visit.get(&path).await.status(), 404);
    assert_eq!(visit.post(&path, &approve(&original)).await.status(), 404);
    assert!(
        visit
            .http()
            .history()
            .await
            .iter()
            .all(|row| row["kind"] != "version")
    );
}

async fn assert_wrong_clients_do_not_acknowledge(
    visit: &Visit,
    pair: [(&str, &str); 2],
    received: u32,
) {
    let before = visit.http().history().await;
    for ((_, token), (other, _)) in [(pair[0], pair[1]), (pair[1], pair[0])] {
        let unknown = visit
            .http()
            .read_received("unknown", token, received)
            .await
            .problem(404);
        same_problem(
            visit.http().read_received(other, token, received).await,
            &unknown,
        );
    }
    assert_eq!(visit.http().history().await, before);
}

#[tokio::test]
async fn two_permissions_refresh_from_one_change_and_revoking_one_leaves_the_other_current() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let bento_token = BENTO.token(visit.http()).await;
    let (bento_request, path, original) = combined(&visit, &model, &bento_token).await;
    let pending = visit.post(&path, &redraft(&original, "4")).await;
    assert_eq!(pending.headers()[header::REFRESH], "2");
    let mut call = model.accept().await;
    assert_eq!(numbers(&call), [1, 2, 3, 5]);
    draft(&mut call, ALLOWED, &[3, 5]).await;
    clear(&model).await;
    let revised = page(visit.get(&path).await, 200).await;
    let (_, bento) = crate::browser::choice::destination(
        visit.post(&path, &approve(&revised)).await,
        &bento_request,
    )
    .await;
    let bento = bento.unwrap();

    let planner_token = TIFFIN.token(visit.http()).await;
    let planner_request = field(
        &visit
            .http()
            .ask(Some(&planner_token), TIFFIN.ask_body(Terms::new(60, 10)))
            .await
            .expect(201)
            .body,
        "request",
    );
    let path = format!("{CONNECT}{planner_request}");
    let (response, ()) = tokio::join!(visit.get(&path), async {
        let mut call = model.accept().await;
        assert_eq!(numbers(&call), [1, 2, 3, 4, 5]);
        draft(&mut call, COMBINED, &[3, 4, 5]).await;
    });
    let initial = page(response, 200).await;
    let approved = visit.post(&path, &approve(&initial)).await;
    assert_eq!(approved.status(), 200);
    let redirect = approved.headers()[header::REFRESH]
        .to_str()
        .unwrap()
        .strip_prefix("0; url=")
        .unwrap();
    let address = url::Url::parse(redirect).unwrap();
    assert!(redirect.starts_with(&format!(
        "{}?request={planner_request}&",
        TIFFIN.return_address()
    )));
    let planner = permission_from(&address);
    assert_ne!(bento, planner);

    let pair = [
        (bento.as_str(), bento_token.as_str()),
        (planner.as_str(), planner_token.as_str()),
    ];
    for ((id, token), (request_id, initial_text)) in pair
        .into_iter()
        .zip([(&bento_request, ALLOWED), (&planner_request, COMBINED)])
    {
        let first = visit
            .http()
            .read_with_request(id, token, request_id)
            .await
            .expect(200);
        assert_eq!(first.body["answer"]["text"], initial_text);
    }
    assert_wrong_clients_do_not_acknowledge(&visit, pair, 1).await;
    for (id, token) in pair {
        let read = visit.http().read_received(id, token, 0).await.expect(200);
        assert_eq!(read.body["answer"]["version"], 1);
    }
    let history = visit.http().history().await;
    assert!(
        history
            .iter()
            .filter(|entry| entry["kind"] == "read")
            .all(|entry| entry["highestReceived"] == 0)
    );
    for (id, token) in pair {
        assert_eq!(current(&visit, id, token, 1).await["version"], 1);
    }

    add(&visit, LATER).await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    const PLANNER_LATER: &str = "I prefer soups and sandwiches and like falafel for lunch.";
    let mut refreshed = Vec::new();
    for _ in pair {
        let mut call = model.accept().await;
        let prompt = call.body["messages"][1]["content"].as_str().unwrap();
        assert!(prompt.contains(&format!("6. {LATER}")));
        if prompt.contains(BENTO.question) {
            assert!(prompt.contains(BENTO.purpose));
            assert_eq!(numbers(&call), [1, 2, 3, 5, 6]);
            assert!(!prompt.contains(FALAFEL));
            draft(&mut call, LATER, &[6]).await;
            let mut check = model.accept().await;
            check_prompt(&check, &[FALAFEL], LATER);
            reply(
                &mut check,
                json!({"verdicts":[{"sentence":1,"tells":false}]}),
            )
            .await;
            refreshed.push("bento");
        } else {
            assert!(prompt.contains(TIFFIN.question));
            assert!(prompt.contains(TIFFIN.purpose));
            assert_eq!(numbers(&call), [1, 2, 3, 4, 5, 6]);
            assert!(prompt.contains(FALAFEL));
            draft(&mut call, PLANNER_LATER, &[4, 6]).await;
            refreshed.push("planner");
        }
    }
    refreshed.sort_unstable();
    assert_eq!(refreshed, ["bento", "planner"]);
    assert_eq!(written(&visit, &bento, 2).await["text"], LATER);
    assert_eq!(written(&visit, &planner, 2).await["text"], PLANNER_LATER);
    for (id, token) in pair {
        assert_eq!(current(&visit, id, token, 1).await["version"], 2);
    }

    visit
        .http()
        .owner(
            Method::DELETE,
            &format!("/owner/permissions/{bento}"),
            Value::Null,
        )
        .await
        .expect(204);
    assert_wrong_clients_do_not_acknowledge(&visit, pair, 2).await;
    let denied = visit
        .http()
        .read_received(&bento, &bento_token, 2)
        .await
        .expect(200);
    assert_eq!(denied.body["status"], "revoked");
    assert!(denied.body["answer"].is_null());
    assert_eq!(
        current(&visit, &planner, &planner_token, 2).await["text"],
        PLANNER_LATER
    );

    add(&visit, NEXT).await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    let mut call = model.accept().await;
    let prompt = call.body["messages"][1]["content"].as_str().unwrap();
    assert!(prompt.contains(TIFFIN.question));
    assert!(prompt.contains(&format!("7. {NEXT}")));
    draft(&mut call, NEXT, &[7]).await;
    assert_eq!(written(&visit, &planner, 3).await["text"], NEXT);
    no_later_call(&model).await;
    let history = visit.http().history().await;
    assert!(
        history.iter().all(|row| row["permission"] != bento
            || row["kind"] != "version"
            || row["version"] != 3)
    );
}
