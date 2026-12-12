use std::{io::Write, net::TcpStream, time::Duration};

use clap::Parser;
use openangel_conformance::{HeldState, Outcome, ReadQuery};
use serde_json::json;
use tokio::time::{sleep, timeout};

use super::{ANSWERS, FIRST, V1, check_empty};
use crate::{
    Args,
    error::Result,
    personal::{
        script::{REQUEST, Reply},
        scripted::{Fixture, answer, deadline},
    },
};

async fn pending_revocation() -> Result<(Fixture, TcpStream)> {
    let reference = std::env::var_os("OA_TEST_REFERENCE").expect("set OA_TEST_REFERENCE");
    let args = Args::parse_from([
        "check".into(),
        "--check-restores".into(),
        "--".into(),
        reference,
    ]);
    let until = deadline();
    let mut f = Fixture::start(&args, [], [Reply::json(answer(V1, until))]).await?;
    f.seed(V1, until).await?;
    f.script
        .extend([Reply::json(json!({"status":"revoked"})).delayed(Duration::from_millis(400))]);

    let mut caller = TcpStream::connect(&f.company.listen)?;
    write!(
        caller,
        "POST /sync HTTP/1.1\r\nHost: {}\r\nContent-Length: 0\r\n\r\n",
        f.company.listen
    )?;
    timeout(Duration::from_secs(3), async {
        while f.reads().len() < 2 {
            sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the reference recipient did not send a later read");
    f.expect_reads(&[ReadQuery::Request(REQUEST.into()), ReadQuery::Received(1)])?;
    assert!(f.reads()[1].answered_at.is_none());
    Ok((f, caller))
}

#[tokio::test]
#[ignore = "launches the reference recipient"]
async fn interruption_abandons_the_old_permission_even_after_a_second_restore() -> Result<()> {
    let (mut f, caller) = pending_revocation().await?;
    f.company.kill()?;
    drop(caller);
    let quiet = f.script.log.mark();
    let backup = f.company.recovery()?.snapshot(FIRST)?;
    for restore in [false, true] {
        if restore {
            f.company.stop().await?;
            f.company.install_backup(&backup)?;
        }
        let first = f.company.launch_recovery(ANSWERS).await?;
        check_empty(&first, HeldState::None)?;
        f.company.sync(Outcome::NotConnected).await?;
        f.company.recovery()?.inspect(ANSWERS)?;
        f.script.log.quiet_since(quiet)?;
    }
    Ok(())
}

#[tokio::test]
#[ignore = "launches the reference recipient"]
async fn losing_the_sync_caller_does_not_cancel_the_permission_read() -> Result<()> {
    let (mut f, caller) = pending_revocation().await?;
    drop(caller);
    let quiet = f.script.log.mark();
    timeout(Duration::from_secs(3), async {
        while f.company.personalization().await?["state"] != "revoked" {
            sleep(Duration::from_millis(10)).await;
        }
        Ok::<_, crate::error::StepError>(())
    })
    .await
    .expect("the reference recipient did not apply the revocation")?;
    assert!(f.reads()[1].answered_at.is_some());
    f.company.recovery()?.inspect(ANSWERS)?;
    f.company.stop().await?;
    let first = f.company.launch_recovery(ANSWERS).await?;
    check_empty(&first, HeldState::Revoked)?;
    f.company.sync(Outcome::Revoked).await?;
    f.script.log.quiet_since(quiet)
}
