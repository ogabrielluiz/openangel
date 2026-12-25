//! Rule 10: a text that the person refused does not come back by itself.

use super::*;

const COAT: &str = "My coat is black.";

const STAYS_OUT: &str = "Your agent will not use that text from now on.";

async fn refuse(visit: &Visit, id: &str) {
    let path = format!("/permissions/{id}");
    let waiting = page(held_page(visit, &path).await, 200).await;
    assert!(waiting.contains(LATER));
    decide(visit, &path, &waiting, "drop").await;
}

/// The agent has its draft, and neither sends it nor asks about it.
async fn nothing_comes_of_it(visit: &Visit, model: &Listener, id: &str, token: &str, version: u32) {
    no_later_call(model).await;
    let answer = current(visit, id, token, version).await;
    assert_eq!(answer["version"], version, "{answer}");
    let shown = page(visit.get(&format!("/permissions/{id}")).await, 200).await;
    assert!(!shown.contains("Waiting for you"));
}

#[tokio::test]
async fn a_text_refused_when_the_check_was_unsure_does_not_go_out_later() {
    for check_fails in [false, true] {
        let model = Listener::start().await;
        let visit = visit(&model, Duration::from_secs(2)).await;
        let token = BENTO.token(visit.http()).await;
        let (id, request) = share(&visit, &model, &token).await;
        due(&visit, &id, &request, &token).await;
        add(&visit, LATER).await;
        write(&model, LATER, 3).await;
        let mut check = model.accept().await;
        if check_fails {
            let failed = check.send("500 Internal Server Error", "", "{}");
            failed.await.unwrap();
        } else {
            let tells = json!({"verdicts":[{"sentence":1,"tells":true}]});
            reply(&mut check, tells).await;
        }
        refuse(&visit, &id).await;

        add(&visit, COAT).await;
        write(&model, LATER, 3).await;
        nothing_comes_of_it(&visit, &model, &id, &token, 1).await;
    }
}

#[tokio::test]
async fn a_text_refused_after_a_set_aside_does_not_go_out_later() {
    let model = Listener::start().await;
    let (visit, token, id) = start(&model, UNSEEN).await;
    let path = format!("/permissions/{id}");
    let answer = format!("/owner/answers/{id}");
    let aside = visit.http().owner(Method::DELETE, &answer, Value::Null);
    aside.await.expect(204);
    add(&visit, LATER).await;
    write(&model, LATER, 3).await;
    refuse(&visit, &id).await;
    add(&visit, NEXT).await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    write(&model, NEXT, 4).await;
    let waiting = page(held_page(&visit, &path).await, 200).await;
    decide(&visit, &path, &waiting, "send").await;
    receive(&visit, &id, &token, 2).await;

    // Nothing holds a new text back now, except that the person refused this one.
    visit.server.clock.advance(TimeDelta::seconds(60));
    add(&visit, COAT).await;
    write(&model, LATER, 3).await;
    nothing_comes_of_it(&visit, &model, &id, &token, 2).await;
}

#[tokio::test]
async fn the_agent_asks_about_a_refused_text_again_only_after_the_person_approved_it() {
    let model = Listener::start().await;
    let (visit, token, id) = start_seen_first(&model).await;
    let path = format!("/permissions/{id}");
    add(&visit, LATER).await;
    write(&model, LATER, 3).await;
    refuse(&visit, &id).await;
    add(&visit, COAT).await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    write(&model, LATER, 3).await;
    nothing_comes_of_it(&visit, &model, &id, &token, 1).await;

    add(&visit, NEXT).await;
    write(&model, NEXT, 5).await;
    let other = page(held_page(&visit, &path).await, 200).await;
    assert!(other.contains(NEXT));

    // Another refusal leaves the first one in place.
    decide(&visit, &path, &other, "drop").await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    add(&visit, "My boots are red.").await;
    write(&model, LATER, 3).await;
    nothing_comes_of_it(&visit, &model, &id, &token, 1).await;

    for text in [LATER, "I like rice."] {
        let answer = format!("/owner/answers/{id}");
        let typed = visit.http();
        let typed = typed.owner(Method::POST, &answer, json!({"text": text}));
        let version = typed.await.expect(200).body["version"].as_u64().unwrap();
        receive(&visit, &id, &token, version as u32).await;
    }
    visit.server.clock.advance(TimeDelta::seconds(60));
    add(&visit, "My hat is black.").await;
    write(&model, LATER, 3).await;
    let again = page(held_page(&visit, &path).await, 200).await;
    assert!(again.contains(LATER));
}

/// The person typed an answer in the meantime, so the text had stopped waiting.
#[tokio::test]
async fn a_text_refused_on_an_old_page_does_not_come_back() {
    let words = "I like \"spicy\" <b>soup</b> & rice, don't you?";
    let model = Listener::start().await;
    let (visit, token, id) = start_seen_first(&model).await;
    let path = format!("/permissions/{id}");
    add(&visit, LATER).await;
    write(&model, words, 3).await;
    let old = page(held_page(&visit, &path).await, 200).await;
    type_text(&visit, &id, &token, "I like rice.").await;

    let late = page(press(&visit, &path, &old, "drop").await, 200).await;
    assert!(late.contains(STAYS_OUT));
    visit.server.clock.advance(TimeDelta::seconds(60));
    add(&visit, COAT).await;
    write(&model, words, 3).await;
    nothing_comes_of_it(&visit, &model, &id, &token, 2).await;
}

/// The agent wrote the same text once more, from more notes, and an older page still shows it.
#[tokio::test]
async fn a_text_refused_on_the_page_of_its_first_writing_stays_out_until_a_newer_note() {
    let model = Listener::start().await;
    let (visit, token, id) = start_seen_first(&model).await;
    let path = format!("/permissions/{id}");
    add(&visit, LATER).await;
    write(&model, LATER, 3).await;
    let old = page(held_page(&visit, &path).await, 200).await;
    type_text(&visit, &id, &token, "I like rice.").await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    add(&visit, COAT).await;
    write(&model, LATER, 3).await;
    held_page(&visit, &path).await;

    decide(&visit, &path, &old, "drop").await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    nothing_comes_of_it(&visit, &model, &id, &token, 2).await;
}

#[tokio::test]
async fn refusing_a_text_that_was_sent_says_that_the_person_shares_it() {
    let model = Listener::start().await;
    let (visit, token, id) = start_seen_first(&model).await;
    let path = format!("/permissions/{id}");
    add(&visit, LATER).await;
    write(&model, LATER, 3).await;
    let old = page(held_page(&visit, &path).await, 200).await;
    decide(&visit, &path, &old, "send").await;

    let late = page(press(&visit, &path, &old, "drop").await, 200).await;
    assert!(late.contains("You are sharing that text now. To take it back, stop sharing."));
    assert_eq!(current(&visit, &id, &token, 1).await["text"], LATER);
}
