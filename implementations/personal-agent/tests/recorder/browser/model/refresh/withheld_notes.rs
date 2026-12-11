use super::*;

fn assert_no_removed_note(call: &Call, at: &str) {
    let user = call.body["messages"][1]["content"].as_str().unwrap();
    assert!(
        !user.contains(PRIVATE_NOTES[0]),
        "{at}: a note taken out (shared by a kept and a removed sentence) reached the model"
    );
    assert!(
        !user.contains(PRIVATE_NOTES[1]),
        "{at}: a note taken out reached the model"
    );
}

/// Wall 1 across states: a note shared by a kept and a removed sentence, more than fifty newer notes,
/// a held text sent, an agent version, a set-aside, a typed answer, a restart. Every call is looked at.
#[tokio::test]
async fn removed_notes_stay_out_across_answer_changes_and_restart() {
    let model = Listener::start().await;
    let mut visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    let (id, request) = share_draft(&visit, &model, &token, "keep=0", [vec![1], vec![1, 2]]).await;
    due(&visit, &id, &request, &token).await;
    model.no_call().await;
    let path = format!("/permissions/{id}");
    add(&visit, "The first new note.").await;
    let mut first = model.accept().await;
    assert_no_removed_note(&first, "on the first later call");
    for n in 1..55 {
        add(&visit, &format!("Note {n} says nothing much.")).await;
    }
    first.reply(&[]).await;
    no_later_call(&model).await;
    visit.server.clock.advance(TimeDelta::minutes(10));
    let mut call = model.accept().await;
    assert_no_removed_note(&call, "first call after 55 newer notes");
    let sent = numbers(&call);
    let newest = *sent.iter().max().unwrap();
    reply(
        &mut call,
        json!({"sentences":[{"text":LATER,"notes":[newest]}]}),
    )
    .await;
    clear(&model).await;
    let held = page(held_page(&visit, &path).await, 200).await;
    assert!(held.contains("without one of the notes"));
    decide(&visit, &path, &held, "send").await;
    current(&visit, &id, &token, 2).await;
    current(&visit, &id, &token, 2).await;
    visit.server.clock.advance(TimeDelta::seconds(60));

    add(&visit, NEXT).await;
    let mut call = model.accept().await;
    assert_no_removed_note(&call, "after the held text was sent");
    let sent = numbers(&call);
    assert!(
        sent.contains(&newest),
        "the note behind the current answer was not sent"
    );
    let next = *sent.iter().max().unwrap();
    reply(
        &mut call,
        json!({"sentences":[{"text":NEXT,"notes":[next]}]}),
    )
    .await;
    clear(&model).await;
    assert_eq!(written(&visit, &id, 3).await["author"], "personalAgent");
    current(&visit, &id, &token, 3).await;
    current(&visit, &id, &token, 3).await;

    visit
        .http()
        .owner(Method::DELETE, &format!("/owner/answers/{id}"), Value::Null)
        .await
        .expect(204);
    add(&visit, "I tried a bakery near work.").await;
    let mut call = model.accept().await;
    assert_no_removed_note(&call, "after the person set the answer aside");
    let newest = *numbers(&call).iter().max().unwrap();
    reply(
        &mut call,
        json!({"sentences":[{"text":"I tried a bakery near work.","notes":[newest]}]}),
    )
    .await;
    clear(&model).await;
    let held = page(held_page(&visit, &path).await, 200).await;
    decide(&visit, &path, &held, "drop").await;

    visit
        .http()
        .owner(
            Method::POST,
            &format!("/owner/answers/{id}"),
            json!({"text":"I like rice."}),
        )
        .await
        .expect(200);
    let typed = visit.http().read_received(&id, &token, 3).await.body["answer"]["version"]
        .as_u64()
        .unwrap() as u32;
    visit.http().read_received(&id, &token, typed).await;
    visit.server.clock.advance(TimeDelta::seconds(60));
    add(&visit, "Rice bowls are my weekday default.").await;
    let mut call = model.accept().await;
    assert_no_removed_note(&call, "after the person typed an answer");
    let newest = *numbers(&call).iter().max().unwrap();
    reply(
        &mut call,
        json!({"sentences":[{"text":"Rice bowls are my weekday default.","notes":[newest]}]}),
    )
    .await;
    clear(&model).await;
    held_page(&visit, &path).await;

    let local = Arc::new(
        ModelDrafter::new(
            model.endpoint().parse().unwrap(),
            "fixture-model".into(),
            None,
            DraftEffort::Low,
        )
        .unwrap(),
    );
    visit.server.restart(local.clone(), Some(local)).await;
    model.no_call().await;
    let held_after = page(visit.get(&path).await, 200).await;
    decide(&visit, &path, &held_after, "drop").await;
    add(&visit, "A last note after the restart.").await;
    let call = model.accept().await;
    assert_no_removed_note(&call, "after a restart");
}
