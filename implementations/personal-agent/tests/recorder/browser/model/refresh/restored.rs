use super::*;

const LOST: &str = "Your agent lost your newest text.";

async fn restore(visit: &mut Visit, model: &Listener, copy: &[u8]) {
    let agent = local(model);
    let server = &mut visit.server;
    server.restore_with(copy, agent.clone(), Some(agent)).await;
}

#[tokio::test]
async fn what_waited_before_an_answer_was_set_aside_does_not_wait_again_after_a_restore() {
    let model = Listener::start().await;
    let (mut visit, token, id) = start_seen_first(&model).await;
    let path = format!("/permissions/{id}");
    set_aside(&visit, &id).await;
    add(&visit, LATER).await;
    write(&model, LATER, 3).await;
    let waiting = page(held_page(&visit, &path).await, 200).await;
    let copy = visit.server.copy_store();
    set_aside(&visit, &id).await;
    restore(&mut visit, &model, &copy).await;

    send_too_late(&visit, &path, &waiting).await;
    assert!(current(&visit, &id, &token, 1).await.is_null());
}

#[tokio::test]
async fn the_history_is_the_same_after_a_restore_that_lost_a_set_aside() {
    let model = Listener::start().await;
    let (mut visit, _, id) = start_seen_first(&model).await;
    add(&visit, LATER).await;
    write(&model, LATER, 3).await;
    held_page(&visit, &format!("/permissions/{id}")).await;
    let copy = visit.server.copy_store();
    set_aside(&visit, &id).await;
    let history = visit.http().history().await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    restore(&mut visit, &model, &copy).await;

    assert_eq!(visit.http().history().await, history);
}

/// The person sets the answer aside twice. The second time takes away the text that waits, and only
/// that one is lost.
#[tokio::test]
async fn setting_an_answer_aside_again_is_one_more_entry_in_the_history_after_a_restore() {
    for newest_lost in [false, true] {
        let model = Listener::start().await;
        let (mut visit, token, id) = start_seen_first(&model).await;
        let path = format!("/permissions/{id}");
        if newest_lost {
            let copy = visit.server.copy_store();
            type_text(&visit, &id, &token, "I like rice.").await;
            restore(&mut visit, &model, &copy).await;
            let question = page(visit.get(&path).await, 200).await;
            decide(&visit, &path, &question, "aside").await;
        } else {
            set_aside(&visit, &id).await;
        }
        visit.server.clock.advance(TimeDelta::seconds(60));
        add(&visit, LATER).await;
        write(&model, LATER, 3).await;
        held_page(&visit, &path).await;
        let copy = visit.server.copy_store();
        let before = visit.http().history().await;
        visit.server.clock.advance(TimeDelta::seconds(60));
        set_aside(&visit, &id).await;
        restore(&mut visit, &model, &copy).await;

        let history = visit.http().history().await;
        let added = &history[before.len()..];
        assert_eq!(added.len(), 1, "{newest_lost}");
        assert_eq!(added[0]["kind"], "heldDiscarded");
        assert!(history.is_sorted_by_key(|event| time(&event["at"])));
    }
}

#[tokio::test]
async fn the_agent_writes_nothing_while_the_newest_text_is_lost() {
    let model = Listener::start().await;
    let (mut visit, token, id) = start_seen_first(&model).await;
    let path = format!("/permissions/{id}");
    let first = current(&visit, &id, &token, 1).await["text"].clone();
    add(&visit, LATER).await;
    write(&model, LATER, 3).await;
    // The copy is made while a text waits, and the person sends that text after it.
    let waiting = page(held_page(&visit, &path).await, 200).await;
    let copy = visit.server.copy_store();
    decide(&visit, &path, &waiting, "send").await;
    assert_eq!(current(&visit, &id, &token, 1).await["version"], 2);
    restore(&mut visit, &model, &copy).await;

    let late = send_too_late(&visit, &path, &waiting).await;
    assert!(page(late, 200).await.contains(LOST));
    let read = visit.http().read_received(&id, &token, 2).await;
    read.problem(503);
    add(&visit, NEXT).await;
    visit.server.clock.advance(TimeDelta::seconds(600));
    no_later_call(&model).await;

    let lost = page(visit.get(&path).await, 200).await;
    decide(&visit, &path, &lost, "send").await;
    let answer = current(&visit, &id, &token, 2).await;
    assert_eq!(answer["text"], first);
    assert_eq!(answer["version"], 3);
    current(&visit, &id, &token, 3).await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    write(&model, NEXT, 4).await;
    let next = page(held_page(&visit, &path).await, 200).await;
    assert!(next.contains(NEXT));
}

/// No text has arrived at Bento, so rule 3 makes the agent ask about another one.
#[tokio::test]
async fn the_agent_asks_again_after_the_person_set_a_text_aside_that_the_store_lost() {
    let model = Listener::start().await;
    let mut visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, _) = share(&visit, &model, &token).await;
    let path = format!("/permissions/{id}");
    set_aside(&visit, &id).await;
    write(&model, LATER, 1).await;
    clear(&model).await;
    let waiting = page(held_page(&visit, &path).await, 200).await;
    let copy = visit.server.copy_store();
    decide(&visit, &path, &waiting, "send").await;
    set_aside(&visit, &id).await;
    // The agent is writing already when the store goes back.
    drop(model.accept().await);
    restore(&mut visit, &model, &copy).await;

    write(&model, NEXT, 1).await;
    clear(&model).await;
    let next = page(held_page(&visit, &path).await, 200).await;
    assert!(next.contains(NEXT));
}

/// How the store fell behind the record.
#[derive(Clone, Copy, Debug)]
enum Behind {
    FailedSave,
    OlderCopy,
}

#[tokio::test]
async fn a_text_still_waits_after_another_decision_was_lost() {
    for behind in [Behind::FailedSave, Behind::OlderCopy] {
        for arrived in [false, true] {
            let model = Listener::start().await;
            let mut visit = visit(&model, Duration::from_secs(2)).await;
            let token = BENTO.token(visit.http()).await;
            let (id, handle) = share(&visit, &model, &token).await;
            if arrived {
                due(&visit, &id, &handle, &token).await;
            }
            // Rule 3 asks for a new text at once if version 1 never arrived. If it did, rule 14
            // waits for a new note.
            set_aside(&visit, &id).await;
            if arrived {
                add(&visit, LATER).await;
            }
            write(&model, LATER, if arrived { 3 } else { 1 }).await;
            clear(&model).await;
            let path = format!("/permissions/{id}");
            let waiting = page(held_page(&visit, &path).await, 200).await;
            if !arrived {
                let read = visit.http().read_with_request(&id, &token, &handle).await;
                read.expect(200);
            }

            let copy = visit.server.copy_store();
            let other = request(visit.http(), &token).await;
            let no = json!({"decision": "doNotShare"});
            match behind {
                Behind::FailedSave => {
                    visit.server.stop_saving();
                    visit.http().decide(&other, no).await.problem(500);
                    visit.server.save_again();
                }
                Behind::OlderCopy => {
                    visit.http().decide(&other, no).await.expect(200);
                    restore(&mut visit, &model, &copy).await;
                }
            }

            assert!(current(&visit, &id, &token, 1).await.is_null());
            decide(&visit, &path, &waiting, "send").await;
            let answer = current(&visit, &id, &token, 1).await;
            assert_eq!(answer["text"], LATER, "{behind:?} {arrived}");
        }
    }
}

/// The person refuses an older text on a page that they left open. They have decided nothing about
/// the text that waits.
#[tokio::test]
async fn a_text_still_waits_after_the_refusal_of_an_older_one_was_lost() {
    for behind in [Behind::FailedSave, Behind::OlderCopy] {
        let model = Listener::start().await;
        let (mut visit, token, id) = start_seen_first(&model).await;
        let path = format!("/permissions/{id}");
        set_aside(&visit, &id).await;
        add(&visit, LATER).await;
        write(&model, LATER, 3).await;
        let older = page(held_page(&visit, &path).await, 200).await;
        set_aside(&visit, &id).await;
        visit.server.clock.advance(TimeDelta::seconds(60));
        write(&model, NEXT, 3).await;
        let waiting = page(held_page(&visit, &path).await, 200).await;

        match behind {
            Behind::FailedSave => {
                visit.server.stop_saving();
                page(press(&visit, &path, &older, "drop").await, 500).await;
                visit.server.save_again();
            }
            Behind::OlderCopy => {
                let copy = visit.server.copy_store();
                let refused = press(&visit, &path, &older, "drop").await;
                assert!(page(refused, 200).await.contains(STAYS_OUT));
                restore(&mut visit, &model, &copy).await;
            }
        }

        assert!(current(&visit, &id, &token, 1).await.is_null());
        decide(&visit, &path, &waiting, "send").await;
        let answer = current(&visit, &id, &token, 1).await;
        assert_eq!(answer["text"], NEXT, "{behind:?}");
    }
}

/// The page asks about a new text. After the restore the same words are the last ones that the
/// store has, and a refusal there would set the answer aside. The page did not say so.
#[tokio::test]
async fn a_refusal_on_an_older_page_leaves_the_question_about_a_lost_text() {
    let model = Listener::start().await;
    let (mut visit, token, id) = start_seen_first(&model).await;
    let path = format!("/permissions/{id}");
    let first = current(&visit, &id, &token, 1).await["text"].clone();
    let copy = visit.server.copy_store();
    type_text(&visit, &id, &token, "I like rice.").await;
    add(&visit, LATER).await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    write(&model, first.as_str().unwrap(), 3).await;
    let older = page(held_page(&visit, &path).await, 200).await;
    restore(&mut visit, &model, &copy).await;

    let refused = page(press(&visit, &path, &older, "drop").await, 200).await;
    assert!(refused.contains(STAYS_OUT) && refused.contains(LOST));
    visit.server.stop_saving();
    page(press(&visit, &path, &older, "drop").await, 500).await;
    visit.server.save_again();
    let read = visit.http().read_received(&id, &token, 2).await;
    read.problem(503);
    // It is the same question as before, so the button on that page still works.
    decide(&visit, &path, &refused, "send").await;
    assert_eq!(current(&visit, &id, &token, 2).await["version"], 3);
}

/// The person refuses the first text when the agent writes it again. It then came from a newer note
/// than any in the copy, so the refusal is all that can hold back a text from the notes there.
#[tokio::test]
async fn sending_a_refused_text_that_the_agent_asks_about_after_a_restore_ends_the_refusal() {
    let model = Listener::start().await;
    let (mut visit, token, id) = start_seen_first(&model).await;
    let path = format!("/permissions/{id}");
    let answer = current(&visit, &id, &token, 1).await;
    let first = answer["text"].as_str().unwrap();
    add(&visit, LATER).await;
    write(&model, LATER, 3).await;
    held_page(&visit, &path).await;
    let copy = visit.server.copy_store();
    type_text(&visit, &id, &token, "I like rice.").await;
    add(&visit, COAT).await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    write(&model, first, 4).await;
    let waiting = page(held_page(&visit, &path).await, 200).await;
    decide(&visit, &path, &waiting, "drop").await;
    restore(&mut visit, &model, &copy).await;

    let lost = page(visit.get(&path).await, 200).await;
    assert!(lost.contains(LOST));
    decide(&visit, &path, &lost, "send").await;
    receive(&visit, &id, &token, 3).await;
    assert_eq!(current(&visit, &id, &token, 3).await["text"], first);
    visit.server.clock.advance(TimeDelta::seconds(60));
    write(&model, NEXT, 3).await;
    let next = page(held_page(&visit, &path).await, 200).await;
    assert!(next.contains(NEXT));

    // The refused words can come back too.
    decide(&visit, &path, &next, "send").await;
    receive(&visit, &id, &token, 4).await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    add(&visit, COAT).await;
    write(&model, first, 1).await;
    let again = page(held_page(&visit, &path).await, 200).await;
    assert!(again.contains(first));
}

/// The older answer had a text that waits in the same words as the one that the newer answer lost.
#[tokio::test]
async fn a_refusal_for_an_older_answer_leaves_the_question_about_a_lost_text() {
    let model = Listener::start().await;
    let (mut visit, token, older) = start_seen_first(&model).await;
    let path = format!("/permissions/{older}");
    add(&visit, LATER).await;
    write(&model, LATER, 3).await;
    let waiting = page(held_page(&visit, &path).await, 200).await;
    let next = ask(&visit, &model, &token, &[1, 2, 3], &[(LATER, 3)], &[]).await;
    let newer = next.approve_as(&visit, SEEN_FIRST, "keep=0").await;
    due(&visit, &newer, &next.request, &token).await;
    let copy = visit.server.copy_store();
    type_text(&visit, &newer, &token, "I like rice.").await;
    restore(&mut visit, &model, &copy).await;

    let refused = page(press(&visit, &path, &waiting, "drop").await, 200).await;
    assert!(refused.contains(STAYS_OUT));
    let shown = page(visit.get(&format!("/permissions/{newer}")).await, 200).await;
    assert!(shown.contains(LOST));
    let read = visit.http().read_received(&newer, &token, 2).await;
    read.problem(503);
}

#[tokio::test]
async fn a_refusal_that_the_store_could_not_save_still_counts() {
    let model = Listener::start().await;
    let (visit, token, id) = start_seen_first(&model).await;
    let path = format!("/permissions/{id}");
    add(&visit, LATER).await;
    write(&model, LATER, 3).await;
    let waiting = page(held_page(&visit, &path).await, 200).await;
    visit.server.stop_saving();
    let failed = page(press(&visit, &path, &waiting, "drop").await, 500).await;
    assert_eq!(failed, "The page could not be loaded.");
    visit.server.save_again();

    assert!(
        !page(visit.get(&path).await, 200)
            .await
            .contains("Waiting for you")
    );
    let history = visit.http().history().await;
    assert!(history.iter().any(|row| row["kind"] == "heldDropped"));
    // Nothing has changed since the refusal, so the agent does not write again.
    visit.server.clock.advance(TimeDelta::seconds(60));
    no_later_call(&model).await;
    assert_eq!(current(&visit, &id, &token, 1).await["version"], 1);
}

#[tokio::test]
async fn a_refusal_from_before_the_person_typed_the_text_does_not_come_back() {
    let model = Listener::start().await;
    let (mut visit, token, id) = start_seen_first(&model).await;
    let path = format!("/permissions/{id}");
    add(&visit, LATER).await;
    write(&model, LATER, 3).await;
    let waiting = page(held_page(&visit, &path).await, 200).await;
    decide(&visit, &path, &waiting, "drop").await;
    let copy = visit.server.copy_store();
    type_text(&visit, &id, &token, LATER).await;
    restore(&mut visit, &model, &copy).await;

    type_text(&visit, &id, &token, "I like rice.").await;
    add(&visit, NEXT).await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    write(&model, LATER, 3).await;
    let again = page(held_page(&visit, &path).await, 200).await;
    assert!(again.contains(LATER));
}

#[tokio::test]
async fn a_text_refused_after_the_copy_was_made_does_not_go_out() {
    let model = Listener::start().await;
    let mut visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) = share(&visit, &model, &token).await;
    due(&visit, &id, &request, &token).await;
    let path = format!("/permissions/{id}");
    add(&visit, LATER).await;
    let copy = visit.server.copy_store();
    write(&model, LATER, 3).await;
    let tells = json!({"verdicts":[{"sentence":1,"tells":true}]});
    reply(&mut model.accept().await, tells).await;
    let waiting = page(held_page(&visit, &path).await, 200).await;
    decide(&visit, &path, &waiting, "drop").await;
    restore(&mut visit, &model, &copy).await;

    // The agent could write the same thing in other words, and this time the check could clear it.
    visit.server.clock.advance(TimeDelta::seconds(600));
    no_later_call(&model).await;
    assert_eq!(current(&visit, &id, &token, 1).await["version"], 1);
    assert!(
        !page(visit.get(&path).await, 200)
            .await
            .contains("Waiting for you")
    );

    add(&visit, NEXT).await;
    write(&model, NEXT, 4).await;
    clear(&model).await;
    assert_eq!(written(&visit, &id, 2).await["text"], NEXT);
}

/// The person refuses the text on a page from before the restore, while the agent writes it again.
#[tokio::test]
async fn a_text_refused_after_the_store_lost_it_does_not_go_out() {
    let model = Listener::start().await;
    let mut visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) = share(&visit, &model, &token).await;
    due(&visit, &id, &request, &token).await;
    let path = format!("/permissions/{id}");
    add(&visit, LATER).await;
    let copy = visit.server.copy_store();
    write(&model, LATER, 3).await;
    let tells = json!({"verdicts":[{"sentence":1,"tells":true}]});
    reply(&mut model.accept().await, tells).await;
    let open = page(held_page(&visit, &path).await, 200).await;
    restore(&mut visit, &model, &copy).await;

    let mut writing = model.accept().await;
    let refused = press(&visit, &path, &open, "drop").await;
    assert!(page(refused, 200).await.contains(STAYS_OUT));
    let same = json!({"sentences":[{"text":LATER,"notes":[3]}]});
    reply(&mut writing, same).await;
    nothing_comes_of_it(&visit, &model, &id, &token, 1).await;

    add(&visit, COAT).await;
    write(&model, LATER, 3).await;
    nothing_comes_of_it(&visit, &model, &id, &token, 1).await;
}

#[tokio::test]
async fn a_text_refused_while_the_store_has_lost_the_permission_does_not_wait_again() {
    let model = Listener::start().await;
    let mut visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let before_sharing = visit.server.copy_store();
    let both = [vec![1], vec![2]];
    let (id, request) = share_as(&visit, &model, &token, SEEN_FIRST, "keep=0&keep=1", both).await;
    due(&visit, &id, &request, &token).await;
    add(&visit, LATER).await;
    write(&model, LATER, 3).await;
    let path = format!("/permissions/{id}");
    let open = page(held_page(&visit, &path).await, 200).await;
    let newer = visit.server.copy_store();
    restore(&mut visit, &model, &before_sharing).await;

    let refused = press(&visit, &path, &open, "drop").await;
    assert!(page(refused, 200).await.contains(STAYS_OUT));
    restore(&mut visit, &model, &newer).await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    nothing_comes_of_it(&visit, &model, &id, &token, 1).await;
}
