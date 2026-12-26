use super::*;

const TOO_LATE: &str = "Nothing was sent, because that text was no longer waiting for you.";

#[tokio::test]
async fn a_new_text_takes_effect_only_after_the_person_sends_it() {
    let model = Listener::start().await;
    let (visit, token, id) = start_seen_first(&model).await;
    let path = format!("/permissions/{id}");
    add(&visit, LATER).await;
    write(&model, LATER, 3).await;
    let markup = record("after-held-unseen", held_page(&visit, &path).await).await;
    assert!(markup.contains(LATER));
    assert!(markup.contains("Bento gets it only if you send it."));
    let home = record("home-waiting", visit.get("/").await).await;
    assert!(home.contains("A text is waiting for you"));
    assert_eq!(current(&visit, &id, &token, 1).await["version"], 1);
    let history = visit.http().history().await;
    assert!(history.iter().all(|row| row["author"] != "personalAgent"));
    assert!(
        history
            .iter()
            .any(|row| row["kind"] == "held" && row["reason"] == "unseen")
    );

    decide(&visit, &path, &markup, "send").await;
    let answer = current(&visit, &id, &token, 1).await;
    assert_eq!(answer["text"], LATER);
    assert_eq!(answer["version"], 2);
    assert_eq!(written(&visit, &id, 2).await["author"], "person");
    let home = page(visit.get("/").await, 200).await;
    assert!(!home.contains("A text is waiting for you"));
    // A second press finds the text sent and changes nothing.
    decide(&visit, &path, &markup, "send").await;
    assert_eq!(current(&visit, &id, &token, 2).await["version"], 2);
}

#[tokio::test]
async fn the_company_cannot_tell_that_a_text_waits_or_that_the_person_sees_it_first() {
    async fn read(visit: &Visit, id: &str, token: &str) -> Value {
        let read = visit.http().read_received(id, token, 1).await;
        read.expect(200).response
    }
    let model = Listener::start().await;
    let (visit, token, id) = start_seen_first(&model).await;
    let before = read(&visit, &id, &token).await;
    add(&visit, LATER).await;
    write(&model, LATER, 3).await;
    held_page(&visit, &format!("/permissions/{id}")).await;
    assert_eq!(read(&visit, &id, &token).await, before);

    let model = Listener::start().await;
    let (visit, token, id) = start(&model, UNSEEN).await;
    assert_eq!(read(&visit, &id, &token).await, before);
}

#[tokio::test]
async fn after_a_refusal_the_next_question_waits_a_whole_period() {
    // After an answer that the person typed, the agent asks for another reason.
    for typed in [false, true] {
        let model = Listener::start().await;
        let (visit, token, id) = start_seen_first(&model).await;
        let path = format!("/permissions/{id}");
        if typed {
            let answer = format!("/owner/answers/{id}");
            let text = json!({"text":"I like rice."});
            let revise = visit.http().owner(Method::POST, &answer, text);
            revise.await.expect(200);
            current(&visit, &id, &token, 1).await;
        }
        let version = if typed { 2 } else { 1 };
        current(&visit, &id, &token, version).await;
        visit.server.clock.advance(TimeDelta::seconds(60));
        add(&visit, LATER).await;
        write(&model, LATER, 3).await;
        let refused = page(held_page(&visit, &path).await, 200).await;
        visit.server.clock.advance(TimeDelta::seconds(30));
        decide(&visit, &path, &refused, "drop").await;
        add(&visit, NEXT).await;
        visit.server.clock.advance(TimeDelta::seconds(29));
        no_later_call(&model).await;
        visit.server.clock.advance(TimeDelta::seconds(1));
        write(&model, NEXT, 4).await;
        let asked = page(held_page(&visit, &path).await, 200).await;
        assert!(asked.contains(NEXT));
        let answer = current(&visit, &id, &token, version).await;
        assert_eq!(answer["version"], version);
    }
}

#[tokio::test]
async fn sending_a_text_of_a_permission_that_is_gone_says_so() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, _) = share(&visit, &model, &token).await;
    let path = format!("/permissions/{id}");
    let answer = format!("/owner/answers/{id}");
    let aside = visit.http().owner(Method::DELETE, &answer, Value::Null);
    aside.await.expect(204);
    write(&model, LATER, 1).await;
    clear(&model).await;
    let waiting = page(held_page(&visit, &path).await, 200).await;
    // Bento never reads the permission, so rule 2 removes it at `decideBy`.
    visit.server.clock.advance(TimeDelta::minutes(15));
    let late = press(&visit, &path, &waiting, "send").await;
    let markup = record("held-missing", late).await;
    assert!(markup.contains(TOO_LATE));
    let refused = press(&visit, &path, &waiting, "drop").await;
    assert!(page(refused, 200).await.contains(STAYS_OUT));
}

#[tokio::test]
async fn sending_a_text_that_the_agent_cannot_save_says_so_and_sends_nothing() {
    let model = Listener::start().await;
    let (visit, token, id) = start_seen_first(&model).await;
    let path = format!("/permissions/{id}");
    add(&visit, LATER).await;
    write(&model, LATER, 3).await;
    let waiting = page(held_page(&visit, &path).await, 200).await;
    let store = visit.server.data.path().join("openangel.sqlite");
    let store = rusqlite::Connection::open(store).unwrap();
    let refuse = "CREATE TRIGGER refuse BEFORE INSERT ON answer_versions
        BEGIN SELECT RAISE(ABORT, 'test write failure'); END;";
    store.execute_batch(refuse).unwrap();
    let failed = press(&visit, &path, &waiting, "send").await;
    let markup = record("held-not-saved", failed).await;
    assert!(markup.contains("was not sent, because your agent could not save your choice."));
    assert_eq!(current(&visit, &id, &token, 1).await["version"], 1);

    store.execute_batch("DROP TRIGGER refuse").unwrap();
    decide(&visit, &path, &waiting, "send").await;
    assert_eq!(current(&visit, &id, &token, 1).await["text"], LATER);
}

#[derive(Clone, Copy, Debug)]
enum Change {
    Stopped,
    Typed,
    SetAside,
    Refused,
    Replaced,
    TakenBack,
    SharedAgain,
}

#[tokio::test]
async fn sending_a_text_that_no_longer_waits_says_so_and_sends_nothing() {
    for change in [
        Change::Stopped,
        Change::Typed,
        Change::SetAside,
        Change::Refused,
        Change::Replaced,
        Change::TakenBack,
        Change::SharedAgain,
    ] {
        let model = Listener::start().await;
        let (visit, token, id) = start_seen_first(&model).await;
        let path = format!("/permissions/{id}");
        let answer = format!("/owner/answers/{id}");
        let before = current(&visit, &id, &token, 1).await["text"].clone();
        add(&visit, LATER).await;
        write(&model, LATER, 3).await;
        let old = page(held_page(&visit, &path).await, 200).await;
        let expected = match change {
            Change::Stopped => {
                let stop = visit
                    .post(&format!("{path}/stop"), &format!("csrf={}", csrf(&old)))
                    .await;
                assert_eq!(stop.status(), 303);
                Value::Null
            }
            Change::Typed => {
                let text = json!({"text":"I like rice."});
                visit
                    .http()
                    .owner(Method::POST, &answer, text)
                    .await
                    .expect(200);
                json!("I like rice.")
            }
            Change::SetAside => {
                visit
                    .http()
                    .owner(Method::DELETE, &answer, Value::Null)
                    .await
                    .expect(204);
                Value::Null
            }
            Change::Refused => {
                decide(&visit, &path, &old, "drop").await;
                before
            }
            Change::Replaced => {
                decide(&visit, &path, &old, "drop").await;
                visit.server.clock.advance(TimeDelta::seconds(60));
                add(&visit, NEXT).await;
                write(&model, NEXT, 4).await;
                held_page(&visit, &path).await;
                before
            }
            Change::TakenBack => {
                decide(&visit, &path, &old, "send").await;
                let aside = visit.http().owner(Method::DELETE, &answer, Value::Null);
                aside.await.expect(204);
                Value::Null
            }
            Change::SharedAgain => {
                let request = request(visit.http(), &token).await;
                let yes = BENTO.share(Sharing::ShareOnce);
                visit.http().decide(&request, yes).await.expect(200);
                Value::Null
            }
        };
        let late = send_too_late(&visit, &path, &old).await;
        let markup = if matches!(change, Change::Stopped) {
            record("after-held-too-late", late).await
        } else {
            page(late, 200).await
        };
        assert!(markup.contains(TOO_LATE), "{change:?}");
        assert_eq!(
            markup.contains("Waiting for you"),
            matches!(change, Change::Replaced),
            "{change:?}"
        );
        assert_eq!(
            current(&visit, &id, &token, 1).await["text"],
            expected,
            "{change:?}"
        );
        assert!(
            !page(visit.get(&path).await, 200).await.contains(TOO_LATE),
            "the notice belongs to the late press, not to the page"
        );
    }
}
