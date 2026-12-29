//! Rule 10: a text that the person refused does not come back by itself.

use super::*;

const ALREADY_SENT: &str = "You are sharing that text now. To take it back, stop sharing.";

async fn refuse(visit: &Visit, id: &str) {
    let path = format!("/permissions/{id}");
    let waiting = page(held_page(visit, &path).await, 200).await;
    assert!(waiting.contains(LATER));
    decide(visit, &path, &waiting, "drop").await;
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
    set_aside(&visit, &id).await;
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
async fn a_refused_text_stays_refused_until_the_person_approves_it_for_a_new_request() {
    let model = Listener::start().await;
    let (visit, token, older) = start_seen_first(&model).await;
    add(&visit, LATER).await;
    write(&model, LATER, 3).await;
    refuse(&visit, &older).await;

    // The refusal goes along from one answer to the next. In the last one, a new text can go out
    // before the person has seen it.
    let next = ask(&visit, &model, &token, &[1, 2, 3], &[(FIRST, 1)], &[]).await;
    next.approve(&visit, "keep=0").await;
    let next = ask(&visit, &model, &token, &[1, 2, 3], &[(FIRST, 1)], &[]).await;
    let id = next.approve(&visit, "keep=0").await;
    due(&visit, &id, &next.request, &token).await;
    add(&visit, COAT).await;
    write(&model, LATER, 3).await;
    nothing_comes_of_it(&visit, &model, &id, &token, 1).await;

    let next = ask(&visit, &model, &token, &[1, 2, 3, 4], &[(LATER, 3)], &[]).await;
    let id = next.approve(&visit, "keep=0").await;
    due(&visit, &id, &next.request, &token).await;
    add(&visit, NEXT).await;
    write(&model, NEXT, 5).await;
    written(&visit, &id, 2).await;
    receive(&visit, &id, &token, 2).await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    add(&visit, "My hat is black.").await;
    write(&model, LATER, 3).await;
    assert_eq!(written(&visit, &id, 3).await["text"], LATER);
}

/// The draft of a new request is older than the note behind the refused text, so the agent has
/// something new to write from. The refusal is all that can hold it back.
#[tokio::test]
async fn the_agent_writes_from_the_same_notes_only_after_the_person_approved_the_refused_text() {
    for approved in [LATER, FIRST] {
        let model = Listener::start().await;
        let (visit, token, older) = start_seen_first(&model).await;
        let next = ask(&visit, &model, &token, &[1, 2], &[(approved, 1)], &[]).await;
        add(&visit, "I eat soup.").await;
        write(&model, LATER, 3).await;
        refuse(&visit, &older).await;

        let id = next.approve(&visit, "keep=0").await;
        due(&visit, &id, &next.request, &token).await;
        if approved == LATER {
            write(&model, NEXT, 3).await;
            assert_eq!(written(&visit, &id, 2).await["text"], NEXT);
        } else {
            nothing_comes_of_it(&visit, &model, &id, &token, 1).await;
        }
    }
}

/// No text arrives at Bento here, so rule 3 makes the agent ask each time the answer is set aside.
/// The refusal is all that can hold it back.
#[tokio::test]
async fn the_agent_asks_from_the_same_notes_only_after_the_person_typed_the_refused_text() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let cited = [vec![1], vec![2]];
    let (id, _) = share_draft(&visit, &model, &token, "keep=0&keep=1", cited).await;
    let answer = format!("/owner/answers/{id}");
    set_aside(&visit, &id).await;
    write(&model, LATER, 2).await;
    refuse(&visit, &id).await;
    no_later_call(&model).await;

    let words = json!({"text": LATER});
    let typed = visit.http().owner(Method::POST, &answer, words);
    typed.await.expect(200);
    set_aside(&visit, &id).await;
    write(&model, NEXT, 2).await;
    let path = format!("/permissions/{id}");
    let waiting = page(held_page(&visit, &path).await, 200).await;
    assert!(waiting.contains(NEXT));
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
        type_text(&visit, &id, &token, text).await;
    }
    visit.server.clock.advance(TimeDelta::seconds(60));
    add(&visit, "My hat is black.").await;
    write(&model, LATER, 3).await;
    let again = page(held_page(&visit, &path).await, 200).await;
    assert!(again.contains(LATER));
}

/// Why the text had stopped waiting when the person refused it.
#[derive(Clone, Copy, Debug)]
enum Gone {
    Typed,
    Stopped,
    SharedAgain,
}

#[tokio::test]
async fn a_text_refused_on_an_old_page_does_not_come_back() {
    let words = "I like \"spicy\" <b>soup</b> & rice, don't you?";
    for gone in [Gone::Typed, Gone::Stopped, Gone::SharedAgain] {
        let model = Listener::start().await;
        let (visit, token, id) = start_seen_first(&model).await;
        let path = format!("/permissions/{id}");
        add(&visit, LATER).await;
        write(&model, words, 3).await;
        let old = page(held_page(&visit, &path).await, 200).await;
        let refuse = async || {
            let late = page(press(&visit, &path, &old, "drop").await, 200).await;
            assert!(late.contains(STAYS_OUT), "{gone:?}");
        };
        // In the newer answer, a new text can go out before the person has seen it.
        let share_again = async || {
            let next = ask(&visit, &model, &token, &[1, 2, 3], &[(FIRST, 1)], &[]).await;
            (next.approve(&visit, "keep=0").await, next.request)
        };
        let (id, version) = match gone {
            Gone::Typed => {
                type_text(&visit, &id, &token, "I like rice.").await;
                refuse().await;
                visit.server.clock.advance(TimeDelta::seconds(60));
                (id, 2)
            }
            Gone::Stopped => {
                end(&visit, &id).await;
                refuse().await;
                let (newer, request) = share_again().await;
                due(&visit, &newer, &request, &token).await;
                (newer, 1)
            }
            Gone::SharedAgain => {
                let (newer, request) = share_again().await;
                refuse().await;
                due(&visit, &newer, &request, &token).await;
                (newer, 1)
            }
        };

        add(&visit, COAT).await;
        write(&model, words, 3).await;
        nothing_comes_of_it(&visit, &model, &id, &token, version).await;
    }
}

/// The agent wrote the same text for the newer answer, and the older page still shows it.
#[tokio::test]
async fn a_text_refused_on_the_page_of_an_older_answer_does_not_wait_for_the_newer_one() {
    for (choice, waits) in [(SEEN_FIRST, true), (UNSEEN, false)] {
        let model = Listener::start().await;
        let (visit, token, older) = start_seen_first(&model).await;
        let path = format!("/permissions/{older}");
        add(&visit, LATER).await;
        write(&model, LATER, 3).await;
        let old = page(held_page(&visit, &path).await, 200).await;
        let next = ask(&visit, &model, &token, &[1, 2, 3], &[(FIRST, 1)], &[]).await;
        let newer = next.approve_as(&visit, choice, "keep=0").await;
        due(&visit, &newer, &next.request, &token).await;
        add(&visit, COAT).await;
        write(&model, LATER, 3).await;
        if waits {
            held_page(&visit, &format!("/permissions/{newer}")).await;
        } else {
            written(&visit, &newer, 2).await;
        }

        let late = page(press(&visit, &path, &old, "drop").await, 200).await;
        assert!(late.contains(&format!("<a href=\"/permissions/{newer}\">")));
        if waits {
            assert!(late.contains(STAYS_OUT));
            visit.server.clock.advance(TimeDelta::seconds(60));
            nothing_comes_of_it(&visit, &model, &newer, &token, 1).await;
        } else {
            assert!(late.contains(ALREADY_SENT));
            assert_eq!(current(&visit, &newer, &token, 1).await["text"], LATER);
        }
    }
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
    assert!(late.contains(ALREADY_SENT));
    assert_eq!(current(&visit, &id, &token, 1).await["text"], LATER);
}
