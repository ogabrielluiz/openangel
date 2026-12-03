use super::*;

#[tokio::test]
async fn twenty_five_cited_notes_keep_their_places_beside_thirty_newer_ones() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    for n in 3..=25 {
        add(&visit, &format!("Lunch fact {n}.")).await;
    }
    let (id, request) = share_draft(
        &visit,
        &model,
        &token,
        "keep=0&keep=1",
        [(1..=13).collect(), (14..=25).collect()],
    )
    .await;
    for n in 26..=55 {
        add(&visit, &format!("New lunch fact {n}.")).await;
    }
    due(&visit, &id, &request, &token).await;
    let call = model.accept().await;
    assert_eq!(
        numbers(&call),
        [
            1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
            25, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51,
            52, 53, 54, 55,
        ]
    );
}

#[tokio::test]
async fn oldest_cited_note_gives_its_place_to_a_newer_note() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    for n in 3..=26 {
        add(&visit, &format!("Lunch fact {n}.")).await;
    }
    let (id, request) = share_draft(
        &visit,
        &model,
        &token,
        "keep=0&keep=1",
        [(1..=13).collect(), (14..=26).collect()],
    )
    .await;
    for n in 27..=56 {
        add(&visit, &format!("New lunch fact {n}.")).await;
    }
    due(&visit, &id, &request, &token).await;
    let mut call = model.accept().await;
    assert_eq!(
        numbers(&call),
        [
            2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
            26, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52,
            53, 54, 55, 56,
        ]
    );
    reply(
        &mut call,
        json!({"sentences":[{"text":LATER,"notes":[56]}]}),
    )
    .await;
    let held = page(held_page(&visit, &format!("/permissions/{id}")).await, 200).await;
    assert!(held.contains("without one of the notes"));
}

#[tokio::test]
async fn four_thousand_cited_characters_fit_and_one_more_leaves_a_note_out() {
    for (oldest_length, expected) in [(2000, &[3, 4, 5, 6][..]), (2001, &[1, 2, 4, 5, 6][..])] {
        let model = Listener::start().await;
        let visit = visit(&model, Duration::from_secs(2)).await;
        let token = BENTO.token(visit.http()).await;
        add(&visit, &"é".repeat(oldest_length)).await;
        add(&visit, &"b".repeat(2000)).await;
        let (id, request) =
            share_draft(&visit, &model, &token, "keep=0&keep=1", [vec![3], vec![4]]).await;
        add(&visit, &"c".repeat(2000)).await;
        add(&visit, &"d".repeat(2000)).await;
        due(&visit, &id, &request, &token).await;
        let call = model.accept().await;
        assert_eq!(
            numbers(&call),
            expected,
            "oldest note length {oldest_length}"
        );
    }
}

#[tokio::test]
async fn an_older_cited_note_can_fit_after_skipping_a_larger_one() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    add(&visit, &"a".repeat(1500)).await;
    add(&visit, &"b".repeat(2000)).await;
    add(&visit, &"c".repeat(2500)).await;
    let (id, request) = share_draft(
        &visit,
        &model,
        &token,
        "keep=0&keep=1",
        [vec![3, 4], vec![5]],
    )
    .await;
    // Three newer notes of 1,500, 2,000 and 2,000 characters. The first part holds notes 5 and 3,
    // so only the two newest fit beside them. A walk that stopped at note 4 would leave note 3 to
    // the second part, where the three newer notes take its room.
    add(&visit, &"d".repeat(1500)).await;
    add(&visit, &"e".repeat(2000)).await;
    add(&visit, &"f".repeat(2000)).await;
    due(&visit, &id, &request, &token).await;
    let call = model.accept().await;
    assert_eq!(numbers(&call), [3, 5, 7, 8]);
}

#[tokio::test]
async fn taken_out_note_stays_out_with_room_left() {
    let model = Listener::start().await;
    let visit = visit(&model, Duration::from_secs(2)).await;
    let token = BENTO.token(visit.http()).await;
    for n in 3..=26 {
        add(&visit, &format!("Lunch fact {n}.")).await;
    }
    let (id, request) = share_draft(
        &visit,
        &model,
        &token,
        "keep=0",
        [(1..=26).collect(), vec![1]],
    )
    .await;
    for n in 27..=36 {
        add(&visit, &format!("New lunch fact {n}.")).await;
    }
    due(&visit, &id, &request, &token).await;
    let mut call = model.accept().await;
    assert_eq!(
        numbers(&call),
        [
            2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
            26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36,
        ]
    );
    reply(
        &mut call,
        json!({"sentences":[{"text":LATER,"notes":[36]}]}),
    )
    .await;
    clear(&model).await;
    let held = page(held_page(&visit, &format!("/permissions/{id}")).await, 200).await;
    assert!(held.contains("without one of the notes"));
}
