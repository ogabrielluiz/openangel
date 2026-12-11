use openangel_agent::ports::DraftFailure;
use tokio::sync::{mpsc, oneshot};

use super::*;

type Reply = oneshot::Sender<Result<DraftOutput, DraftFailure>>;

struct Gate(mpsc::UnboundedSender<Reply>);

impl Drafter for Gate {
    fn draft(&self, _: &str, _: &str, _: &[DraftNote]) -> DraftFuture<'_> {
        Box::pin(async {
            let (reply, result) = oneshot::channel();
            self.0.send(reply).unwrap();
            result.await.unwrap()
        })
    }
}

async fn gated() -> (Visit, mpsc::UnboundedReceiver<Reply>) {
    let (sender, replies) = mpsc::unbounded_channel();
    (Visit::start(Arc::new(Gate(sender))).await, replies)
}

async fn next(replies: &mut mpsc::UnboundedReceiver<Reply>) -> Reply {
    within(replies.recv())
        .await
        .expect("draft call did not start")
}

#[tokio::test]
async fn two_visits_wait_for_one_draft() {
    let (visit, mut replies) = gated().await;
    let token = BENTO.token(visit.http()).await;
    let path = format!("{CONNECT}{}", request(visit.http(), &token).await);
    let (first, second) = tokio::join!(writing(&visit, &path), writing(&visit, &path));
    assert_eq!(first, second);
    let reply = next(&mut replies).await;
    assert!(replies.try_recv().is_err());
    assert_eq!(
        visit
            .post(
                &path,
                &format!("csrf={}&decision=share&mode=once&keep=0", csrf(&first))
            )
            .await
            .status(),
        403
    );
    assert!(
        reply
            .send(Ok(DraftOutput::File(vec![FIRST.to_owned()])))
            .is_ok()
    );
    assert!(page(visit.get(&path).await, 200).await.contains(FIRST));
    assert!(replies.try_recv().is_err());
}

#[tokio::test]
async fn retry_requires_a_checked_post_and_keeps_one_call_in_flight() {
    let (visit, mut replies) = gated().await;
    let token = BENTO.token(visit.http()).await;
    let path = format!("{CONNECT}{}", request(visit.http(), &token).await);
    let markup = writing(&visit, &path).await;
    next(&mut replies)
        .await
        .send(Err(DraftFailure::Unreachable))
        .unwrap();
    assert!(
        page(visit.get(&path).await, 200)
            .await
            .contains("could not write a draft")
    );
    assert_eq!(visit.post(&path, "decision=again").await.status(), 403);
    assert!(replies.try_recv().is_err());
    let form = format!("csrf={}&decision=again", csrf(&markup));
    let (first, second) = tokio::join!(visit.post(&path, &form), visit.post(&path, &form));
    for response in [first, second] {
        assert_eq!(response.headers()[header::REFRESH], "2");
        assert!(page(response, 200).await.contains("is writing a draft"));
    }
    next(&mut replies)
        .await
        .send(Ok(DraftOutput::File(vec![SECOND.to_owned()])))
        .unwrap();
    assert!(page(visit.get(&path).await, 200).await.contains(SECOND));
    assert!(
        page(visit.post(&path, &form).await, 200)
            .await
            .contains(SECOND)
    );
    assert!(replies.try_recv().is_err());
}

#[tokio::test]
async fn work_that_dies_shows_the_failed_page_and_can_be_tried_again() {
    let (visit, mut replies) = gated().await;
    let token = BENTO.token(visit.http()).await;
    let path = format!("{CONNECT}{}", request(visit.http(), &token).await);
    let markup = writing(&visit, &path).await;
    drop(next(&mut replies).await);
    let failed = visit.get(&path).await;
    assert!(!failed.headers().contains_key(header::REFRESH));
    assert!(page(failed, 200).await.contains("could not write a draft"));
    assert!(replies.try_recv().is_err());
    let form = format!("csrf={}&decision=again", csrf(&markup));
    let response = visit.post(&path, &form).await;
    assert_eq!(response.headers()[header::REFRESH], "2");
    next(&mut replies)
        .await
        .send(Ok(DraftOutput::File(vec![FIRST.to_owned()])))
        .unwrap();
    assert!(page(visit.get(&path).await, 200).await.contains(FIRST));
}

#[tokio::test]
async fn queued_work_waits_for_the_running_call() {
    let (visit, mut replies) = gated().await;
    let token = BENTO.token(visit.http()).await;
    let first = format!("{CONNECT}{}", request(visit.http(), &token).await);
    let second = format!("{CONNECT}{}", request(visit.http(), &token).await);
    writing(&visit, &first).await;
    let first_reply = next(&mut replies).await;
    writing(&visit, &second).await;
    assert!(replies.try_recv().is_err());
    assert!(
        first_reply
            .send(Ok(DraftOutput::File(vec![FIRST.to_owned()])))
            .is_ok()
    );
    next(&mut replies)
        .await
        .send(Ok(DraftOutput::File(vec![SECOND.to_owned()])))
        .unwrap();
    assert!(page(visit.get(&first).await, 200).await.contains(FIRST));
    assert!(page(visit.get(&second).await, 200).await.contains(SECOND));
}

#[tokio::test]
async fn a_draft_that_cannot_be_saved_shows_the_failed_page() {
    let (visit, mut replies) = gated().await;
    let token = BENTO.token(visit.http()).await;
    let path = format!("{CONNECT}{}", request(visit.http(), &token).await);
    let markup = writing(&visit, &path).await;
    let database =
        rusqlite::Connection::open(visit.server.data.path().join("openangel.sqlite")).unwrap();
    database
        .execute_batch(
            // Exercise a failed draft write without breaking the HTTP reads.
            "CREATE TRIGGER refuse_draft BEFORE INSERT ON drafts
         BEGIN SELECT RAISE(ABORT, 'test write failure'); END;",
        )
        .unwrap();
    next(&mut replies)
        .await
        .send(Ok(DraftOutput::File(vec![FIRST.to_owned()])))
        .unwrap();
    let failed = visit.get(&path).await;
    assert!(!failed.headers().contains_key(header::REFRESH));
    assert!(page(failed, 200).await.contains("could not write a draft"));

    database.execute_batch("DROP TRIGGER refuse_draft").unwrap();
    let form = format!("csrf={}&decision=again", csrf(&markup));
    let again = visit.post(&path, &form).await;
    assert_eq!(again.headers()[header::REFRESH], "2");
    next(&mut replies)
        .await
        .send(Ok(DraftOutput::File(vec![SECOND.to_owned()])))
        .unwrap();
    assert!(page(visit.get(&path).await, 200).await.contains(SECOND));
}
