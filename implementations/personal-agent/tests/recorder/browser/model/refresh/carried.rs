//! Rules 5 and 6: what the person removed from one answer stays out of the next one.

use super::*;
use crate::browser::choice::destination;

const LEFT_OUT: &str = "Left out of this answer and later updates";

async fn restore(visit: &mut Visit, model: &Listener, copy: &[u8]) {
    let agent = local(model);
    let server = &mut visit.server;
    server.restore_with(copy, agent.clone(), Some(agent)).await;
}

#[derive(Clone, Copy, Debug)]
enum Last {
    Active,
    Stopped,
    RanOut,
    NeverRead,
}

#[tokio::test]
async fn what_was_removed_stays_out_however_the_last_answer_ended() {
    for last in [Last::Active, Last::Stopped, Last::RanOut, Last::NeverRead] {
        let model = Listener::start().await;
        let visit = visit(&model, Duration::from_secs(2)).await;
        let http = visit.http();
        let token = BENTO.token(http).await;
        let choice = match last {
            Last::RanOut => "mode=once",
            _ => UNSEEN,
        };
        let notes = [vec![1], vec![2]];
        let (older, asked) = share_as(&visit, &model, &token, choice, "keep=0", notes).await;
        if !matches!(last, Last::NeverRead) {
            let read = http.read_with_request(&older, &token, &asked).await;
            read.expect(200);
        }
        let wait = match last {
            Last::Active => 0,
            Last::Stopped => {
                end(&visit, &older).await;
                0
            }
            Last::RanOut => 60,
            Last::NeverRead => 900,
        };
        visit.server.clock.advance(TimeDelta::seconds(wait));

        let next = ask(&visit, &model, &token, &[1], &[(FIRST, 1)], &[SECOND]).await;
        assert!(next.markup.contains(LEFT_OUT), "{last:?}");
        assert!(next.markup.contains(SECOND), "{last:?}");
        assert_eq!(
            posted(&next.markup, "replaces").is_some(),
            matches!(last, Last::Active),
            "{last:?}"
        );
        let id = next.approve(&visit, "keep=0").await;
        let details = page(visit.get(&format!("/permissions/{id}")).await, 200).await;
        assert!(details.contains(&format!("<s>{SECOND}</s>")), "{last:?}");

        // Later texts leave it out too.
        due(&visit, &id, &next.request, &token).await;
        add(&visit, LATER).await;
        write_draft(&model, &[1, 3], &[(LATER, 3)], &[SECOND]).await;
        assert_eq!(written(&visit, &id, 2).await["text"], LATER, "{last:?}");

        // So does a third answer, though the person removed nothing from the second.
        let third = ask(&visit, &model, &token, &[1, 3], &[(FIRST, 1)], &[SECOND]).await;
        assert!(third.markup.contains(SECOND), "{last:?}");
    }
}

#[tokio::test]
async fn an_answer_that_the_person_types_leaves_the_same_things_out_later() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    share(&visit, &model, &token).await;
    let typed = BENTO
        .connect(
            visit.http(),
            &token,
            Terms::new(60, 10),
            Sharing::KeepCurrentUnseen,
        )
        .await;
    let path = format!("/permissions/{}", typed.id);
    let details = page(visit.get(&path).await, 200).await;
    assert!(details.contains(&format!("<s>{SECOND}</s>")));
    due(&visit, &typed.id, &typed.request, &token).await;
    model.no_call().await;
    add(&visit, LATER).await;
    let mut call = model.accept().await;
    assert_eq!(numbers(&call), [1, 3]);
    draft(&mut call, LATER, &[3]).await;
    check_prompt(&model.accept().await, &[SECOND], LATER);
}

#[tokio::test]
async fn only_put_back_ends_a_removal() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    share(&visit, &model, &token).await;
    add(&visit, LATER).await;
    add(&visit, NEXT).await;
    let both = [(FIRST, 1), (LATER, 3)];
    let next = ask(&visit, &model, &token, &[1, 3, 4], &both, &[SECOND]).await;
    let again = record("share-again", visit.get(&next.path).await).await;
    assert_eq!(again, next.markup);

    // The person also unticks a sentence, leaves out a note and clears the box before they put
    // the other sentence back.
    let removal = posted(&again, "put-back").unwrap();
    let hidden = checked_preview(&again);
    let press = format!("{hidden}&{UNSEEN}&keep=0&exclude=4&put-back={removal}");
    let both = [(FIRST, 1), (SECOND, 2)];
    let (response, ()) = tokio::join!(
        visit.post(&next.path, &press),
        write_draft(&model, &[1, 2], &both, &[LATER, NEXT])
    );
    let markup = page(response, 200).await;
    assert!(markup.contains(&format!("<span class=\"out-1\">{SECOND}</span>")));
    assert!(markup.contains("name=\"mode\" value=\"current\" checked"));
    assert!(markup.contains("name=\"see-first\" value=\"yes\">"));
    out_of_date(&visit, &next.path, &press).await;

    let next = Asked { markup, ..next };
    let id = next.approve(&visit, "keep=0&keep=1").await;
    let details = page(visit.get(&format!("/permissions/{id}")).await, 200).await;
    assert!(details.contains(&format!("<s>{LATER}</s>")));
    assert!(details.contains(&format!("<s>{NEXT}</s>")));
    assert!(!details.contains(&format!("<s>{SECOND}</s>")));
    let both = [(FIRST, 1), (SECOND, 2)];
    ask(&visit, &model, &token, &[1, 2], &both, &[LATER, NEXT]).await;
}

/// The person removed the second sentence, was asked again and has put it back.
async fn put_back(visit: &Visit, model: &Listener, token: &str) -> Asked {
    share(visit, model, token).await;
    let next = ask(visit, model, token, &[1], &[(FIRST, 1)], &[SECOND]).await;
    let removal = posted(&next.markup, "put-back").unwrap();
    let hidden = checked_preview(&next.markup);
    let press = format!("{hidden}&{UNSEEN}&keep=0&put-back={removal}");
    let both = [(FIRST, 1), (SECOND, 2)];
    let (response, ()) = tokio::join!(
        visit.post(&next.path, &press),
        write_draft(model, &[1, 2], &both, &[])
    );
    let markup = page(response, 200).await;
    Asked { markup, ..next }
}

#[tokio::test]
async fn a_yes_to_another_question_leaves_what_the_person_put_back() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let next = put_back(&visit, &model, &token).await;
    let both = [(FIRST, 1), (SECOND, 2)];
    let other = ask_other(&TIFFIN, &visit, &model, &token, &[1, 2], &both, &[]).await;
    other.approve(&visit, "keep=0").await;
    next.approve(&visit, "keep=0&keep=1").await;
}

/// The store is behind the record after that, and catches up.
#[tokio::test]
async fn another_choice_that_was_not_saved_leaves_what_the_person_put_back() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let next = put_back(&visit, &model, &token).await;
    let other = TIFFIN.request(visit.http(), &token).await;
    visit.server.stop_saving();
    let no = json!({"decision": "doNotShare"});
    visit.http().decide(&other, no).await.problem(500);
    visit.server.save_again();
    next.approve(&visit, "keep=0&keep=1").await;
}

#[tokio::test]
async fn putting_back_counts_only_with_the_yes() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let next = put_back(&visit, &model, &token).await;
    let no = format!("{}&decision=none", checked_preview(&next.markup));
    destination(visit.post(&next.path, &no).await, &next.request).await;
    ask(&visit, &model, &token, &[1], &[(FIRST, 1)], &[SECOND]).await;
}

#[tokio::test]
async fn an_open_page_leaves_out_what_another_yes_removed() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    add(&visit, LATER).await;
    let both = [(FIRST, 1), (SECOND, 2)];
    let early = ask(&visit, &model, &token, &[1, 2, 3], &both, &[]).await;
    let mut late = ask(&visit, &model, &token, &[1, 2, 3], &both, &[]).await;
    // On this page, the person has left out a note of their own choice.
    let hidden = checked_preview(&late.markup);
    let redraft = format!("{hidden}&decision=redraft&{UNSEEN}&keep=0&keep=1&exclude=3");
    let (response, ()) = tokio::join!(
        visit.post(&late.path, &redraft),
        write_draft(&model, &[1, 2], &both, &[LATER])
    );
    late.markup = page(response, 200).await;
    let older = early.approve(&visit, "keep=0").await;

    let reply = visit
        .post(&late.path, &yes(&late.markup, "keep=0&keep=1"))
        .await;
    assert_eq!(reply.headers()[header::REFRESH], "2; url=?changed");
    let waiting = page(reply, 200).await;
    assert!(waiting.contains(OUT_OF_DATE));
    assert!(waiting.contains("Your agent is writing a draft from your notes."));
    assert!(waiting.contains(SECOND));
    assert_eq!(posted(&waiting, "put-back"), None);
    write_draft(&model, &[1], &[(FIRST, 1)], &[LATER, SECOND]).await;

    // The page opens again by itself, and still says why.
    let reply = visit.get(&format!("{}?changed", late.path)).await;
    assert!(!reply.headers().contains_key(header::REFRESH));
    late.markup = page(reply, 200).await;
    assert!(late.markup.contains(OUT_OF_DATE));
    assert_eq!(posted(&late.markup, "replaces"), Some(older.as_str()));

    // A yes to another question leaves the page as it is.
    let before = page(visit.get(&late.path).await, 200).await;
    TIFFIN
        .connect(visit.http(), &token, Terms::new(60, 10), Sharing::ShareOnce)
        .await;
    assert_eq!(page(visit.get(&late.path).await, 200).await, before);
    let id = late.approve(&visit, "keep=0").await;
    let details = page(visit.get(&format!("/permissions/{id}")).await, 200).await;
    for removed in [LATER, SECOND] {
        assert!(details.contains(&format!("<s>{removed}</s>")), "{removed}");
    }
}

#[tokio::test]
async fn an_open_page_says_that_it_changed_though_the_other_permission_has_ended() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let both = [(FIRST, 1), (SECOND, 2)];
    let early = ask(&visit, &model, &token, &[1, 2], &both, &[]).await;
    let late = ask(&visit, &model, &token, &[1, 2], &both, &[]).await;
    let ended = early.approve(&visit, "keep=0").await;
    end(&visit, &ended).await;
    let both = yes(&late.markup, "keep=0&keep=1");
    tokio::join!(
        out_of_date(&visit, &late.path, &both),
        write_draft(&model, &[1], &[(FIRST, 1)], &[SECOND])
    );
}

#[tokio::test]
async fn an_open_page_that_leaves_it_out_already_keeps_its_draft() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let both = [(FIRST, 1), (SECOND, 2)];
    let shared = ask(&visit, &model, &token, &[1, 2], &both, &[]).await;
    shared.approve(&visit, "keep=0").await;
    let early = ask(&visit, &model, &token, &[1], &[(FIRST, 1)], &[SECOND]).await;
    let mut late = ask(&visit, &model, &token, &[1], &[(FIRST, 1)], &[SECOND]).await;
    early.approve(&visit, "keep=0").await;

    // The page is out of date only because it named the older permission.
    late.markup = out_of_date(&visit, &late.path, &yes(&late.markup, "keep=0")).await;
    assert_eq!(late.markup.matches("name=\"put-back\"").count(), 1);
    late.approve(&visit, "keep=0").await;
}

#[tokio::test]
async fn what_a_lost_yes_removed_stays_out_after_a_restore() {
    let model = Listener::start().await;
    let mut visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let both = [(FIRST, 1), (SECOND, 2)];
    let lost = ask(&visit, &model, &token, &[1, 2], &both, &[]).await;
    let open = ask(&visit, &model, &token, &[1, 2], &both, &[]).await;
    let copy = visit.server.copy_store();
    lost.approve(&visit, "keep=0").await;
    restore(&mut visit, &model, &copy).await;

    // The copy has this page with both sentences.
    let both = yes(&open.markup, "keep=0&keep=1");
    let (markup, ()) = tokio::join!(
        out_of_date(&visit, &open.path, &both),
        write_draft(&model, &[1], &[(FIRST, 1)], &[SECOND])
    );
    assert!(markup.contains(LEFT_OUT));
    let next = ask(&visit, &model, &token, &[1], &[(FIRST, 1)], &[SECOND]).await;

    // A page that leaves it out already is still good after another restore.
    let copy = visit.server.copy_store();
    TIFFIN
        .connect(visit.http(), &token, Terms::new(60, 10), Sharing::ShareOnce)
        .await;
    restore(&mut visit, &model, &copy).await;
    next.approve(&visit, "keep=0").await;
}

#[tokio::test]
async fn a_new_note_never_takes_the_number_of_a_lost_one() {
    for had_notes in [true, false] {
        let model = Listener::start().await;
        let (agent, limit) = (local(&model), Duration::from_secs(2));
        let server = Server::start_without_notes(agent.clone(), Some(agent), limit, true).await;
        let mut visit = Visit::sign_in(server).await;
        let token = BENTO.token(visit.http()).await;
        let empty = visit.server.copy_store();
        seed_private_notes(visit.http()).await;
        let copy = if had_notes {
            visit.server.copy_store()
        } else {
            empty
        };
        add(&visit, LATER).await;
        let both = [(FIRST, 1), (LATER, 3)];
        let lost = ask(&visit, &model, &token, &[1, 2, 3], &both, &[]).await;
        lost.approve(&visit, "keep=0").await;
        restore(&mut visit, &model, &copy).await;

        // Note 3 is lost. A new one with its number would stay out of every draft.
        add(&visit, NEXT).await;
        let given: &[i64] = if had_notes { &[1, 2, 4] } else { &[4] };
        ask(&visit, &model, &token, given, &[(NEXT, 4)], &[LATER]).await;
    }
}

#[tokio::test]
async fn the_notes_of_a_new_store_beside_the_old_record_get_new_numbers() {
    let model = Listener::start().await;
    let mut visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    share(&visit, &model, &token).await;
    visit.server.stop().await;
    std::fs::remove_file(visit.server.store_path()).unwrap();
    let agent = local(&model);
    visit.server.start_again(agent.clone(), Some(agent)).await;
    visit.cookie = signed_in_cookie(visit.http(), &code(&visit.server)).await;

    let token = BENTO.token(visit.http()).await;
    add(&visit, LATER).await;
    add(&visit, NEXT).await;
    let both = [(LATER, 3), (NEXT, 4)];
    ask(&visit, &model, &token, &[3, 4], &both, &[SECOND]).await;
}

/// The person goes back to an older copy, adds a note and removes it, and then finds a newer copy.
#[tokio::test]
async fn a_removal_never_takes_out_another_note_with_the_same_number() {
    let model = Listener::start().await;
    let mut visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let older = visit.server.copy_store();
    add(&visit, NEXT).await;
    let newer = visit.server.copy_store();
    restore(&mut visit, &model, &older).await;
    add(&visit, LATER).await;
    let both = [(FIRST, 1), (LATER, 4)];
    let asked = ask(&visit, &model, &token, &[1, 2, 4], &both, &[]).await;
    asked.approve(&visit, "keep=0").await;
    restore(&mut visit, &model, &newer).await;
    ask(&visit, &model, &token, &[1, 2, 3], &[(NEXT, 3)], &[LATER]).await;
}
