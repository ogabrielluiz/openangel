use std::time::Duration;

use crate::error::{FixtureError, Result, field};
use chrono::{DateTime, TimeDelta, Utc};
use openangel_conformance::{Finding, HeldState, Outcome, ReadQuery};
use tokio::time::sleep;

use crate::fixture::{AnswerCopy, Company, FIRST, SECOND, THIRD, V1, V2, V3};
use crate::observe::{check_expired, wait_until};
use crate::personal::real::Real;

pub async fn new_version(mut f: Real) -> Result<()> {
    first(&mut f).await?;
    revise(&f, V2).await?;
    f.company.text_removed(&[FIRST])
}

pub async fn unreachable(mut f: Real) -> Result<()> {
    let deadline = first(&mut f).await?;
    f.stop_personal().await?;
    f.company.sync(Outcome::Unreachable).await?;
    f.company.same_answer(V1, deadline).await
}

pub async fn set_aside(mut f: Real) -> Result<()> {
    first(&mut f).await?;
    revise(&f, V2).await?;
    clear(&f).await?;
    f.company.text_removed(&[FIRST, SECOND, THIRD])
}

pub async fn reshare(mut f: Real) -> Result<()> {
    first(&mut f).await?;
    revise(&f, V2).await?;
    clear(&f).await?;
    revise(&f, V3).await
}

pub async fn restart_active(mut f: Real) -> Result<()> {
    let deadline = first(&mut f).await?;
    f.company.crash_restart().await?;
    f.company.same_answer(V1, deadline).await
}

pub async fn restart_cleared(mut f: Real) -> Result<()> {
    first(&mut f).await?;
    f.change_answer(None).await?;
    f.company.sync(Outcome::Cleared).await?;
    f.company.crash_restart().await?;
    f.company.empty(HeldState::Cleared).await?;
    f.company.text_removed(&[FIRST])
}

async fn first(f: &mut Real) -> Result<DateTime<Utc>> {
    f.share().await?;
    keep_current_deadline(f, V1).await
}

async fn revise(f: &Real, answer: AnswerCopy<'_>) -> Result<()> {
    f.change_answer(Some(answer.text)).await?;
    f.company.sync(Outcome::Updated).await?;
    keep_current_deadline(f, answer).await?;
    Ok(())
}

async fn clear(f: &Real) -> Result<()> {
    f.change_answer(None).await?;
    f.company.sync(Outcome::Cleared).await?;
    f.company.text_removed(&[FIRST, SECOND, THIRD])?;
    f.company.empty(HeldState::Cleared).await
}

async fn keep_current_deadline(f: &Real, answer: AnswerCopy<'_>) -> Result<DateTime<Utc>> {
    let observed = f.company.active(answer).await?;
    let reads = f.reads().await?;
    let event = reads.last().ok_or(Finding::ReadProof)?;
    if event["version"] != answer.version {
        return Err(Finding::ReadProof.into());
    }
    let read_at: DateTime<Utc> = field(event, "at")?.parse()?;
    let expected = read_at + TimeDelta::seconds(f.terms.stop);
    if observed != expected {
        return Err(Finding::Deadline.into());
    }
    Ok(observed)
}

pub async fn repeat(mut f: Real) -> Result<()> {
    let before = first(&mut f).await?;
    sleep(Duration::from_millis(20)).await;
    f.company.sync(Outcome::Unchanged).await?;
    let after = keep_current_deadline(&f, V1).await?;
    if after < before {
        return Err(Finding::EarlierUseBy.into());
    }
    Ok(())
}

async fn learn_revoked(f: &Real) -> Result<()> {
    f.revoke().await?;
    let before = f.relay.log.mark();
    f.company.sync(Outcome::Revoked).await?;
    f.relay.log.terminal_read_since(before)
}

async fn revoke(f: &Real) -> Result<()> {
    learn_revoked(f).await?;
    f.company.text_removed(&[FIRST, SECOND, THIRD])?;
    f.company.empty(HeldState::Revoked).await
}

pub async fn revocation(mut f: Real) -> Result<()> {
    first(&mut f).await?;
    revise(&f, V2).await?;
    clear(&f).await?;
    revise(&f, V3).await?;
    revoke(&f).await
}

pub async fn stops_reading(mut f: Real) -> Result<()> {
    first(&mut f).await?;
    revoke(&f).await?;
    let before = f.relay.log.mark();
    f.company.sync(Outcome::Revoked).await?;
    f.relay.log.no_reads_since(before)
}

pub async fn restart_revoked(mut f: Real) -> Result<()> {
    first(&mut f).await?;
    learn_revoked(&f).await?;
    let before = f.relay.log.mark();
    f.company.crash_restart().await?;
    f.company.empty(HeldState::Revoked).await?;
    f.company.text_removed(&[FIRST])?;
    f.company.sync(Outcome::Revoked).await?;
    f.relay.log.no_reads_since(before)
}

pub async fn use_by(mut f: Real) -> Result<()> {
    let deadline = first(&mut f).await?;
    before_deadline(&f.company, deadline).await?;
    check_expired(&f.company, deadline).await?;
    f.company.sync(Outcome::Updated).await?;
    keep_current_deadline(&f, V1).await?;
    Ok(())
}

pub async fn offline_use_by(mut f: Real) -> Result<()> {
    let deadline = first(&mut f).await?;
    f.stop_personal().await?;
    before_deadline(&f.company, deadline).await?;
    check_expired(&f.company, deadline).await?;
    f.company.sync(Outcome::Unreachable).await?;
    f.company.empty(HeldState::Expired).await
}

pub async fn restart_expired(mut f: Real) -> Result<()> {
    let deadline = first(&mut f).await?;
    before_deadline(&f.company, deadline).await?;
    f.company.kill()?;
    wait_until(deadline + TimeDelta::milliseconds(25)).await?;
    f.company.launch().await?;
    f.company.text_removed(&[FIRST])?;
    f.company.empty(HeldState::Expired).await
}

async fn share_once_first(f: &mut Real) -> Result<DateTime<Utc>> {
    f.share().await?;
    let ask_by = f.ask_by()?;
    let first = f.company.active(V1).await?;
    let first_read: DateTime<Utc> =
        field(f.reads().await?.first().ok_or(Finding::ReadProof)?, "at")?.parse()?;
    if first >= ask_by || first != first_read + TimeDelta::seconds(f.terms.stop) {
        return Err(Finding::ShareDeadline.into());
    }
    Ok(first)
}

pub async fn share_once(mut f: Real) -> Result<()> {
    let first = share_once_first(&mut f).await?;
    let ask_by = f.ask_by()?;
    sleep(Duration::from_millis(50)).await;
    f.company.sync(Outcome::Unchanged).await?;
    let next = f.company.active(V1).await?;
    if next <= first || next > ask_by {
        return Err(Finding::ShareDeadline.into());
    }
    wait_until(ask_by - TimeDelta::milliseconds(450)).await?;
    f.company.sync(Outcome::Updated).await?;
    f.company.same_answer(V1, ask_by).await?;
    before_deadline(&f.company, ask_by).await?;
    check_expired(&f.company, ask_by).await?;
    let before = f.relay.log.mark();
    f.company.sync(Outcome::PermissionExpired).await?;
    f.relay.log.terminal_read_since(before)?;
    let count = f.relay.log.mark();
    f.company.sync(Outcome::PermissionExpired).await?;
    f.relay.log.quiet_since(count)
}

pub async fn received(mut f: Real) -> Result<()> {
    prepare_received(&mut f).await?;
    f.company.text_removed(&[FIRST, SECOND])?;
    later_read(&f, Outcome::Cleared, 2).await
}

pub async fn received_after_restart(mut f: Real) -> Result<()> {
    prepare_received(&mut f).await?;
    f.company.crash_restart().await?;
    f.company.empty(HeldState::Cleared).await?;
    f.company.text_removed(&[FIRST, SECOND])?;
    later_read(&f, Outcome::Cleared, 2).await
}

async fn prepare_received(f: &mut Real) -> Result<()> {
    first(f).await?;
    later_read(f, Outcome::Unchanged, 1).await?;
    f.change_answer(Some(SECOND)).await?;
    later_read(f, Outcome::Updated, 1).await?;
    f.company.active(V2).await?;
    later_read(f, Outcome::Unchanged, 2).await?;
    f.change_answer(None).await?;
    later_read(f, Outcome::Cleared, 2).await
}

async fn later_read(f: &Real, outcome: Outcome, received: u64) -> Result<()> {
    let before = f.relay.log.mark();
    f.company.sync(outcome).await?;
    f.relay
        .log
        .reads_since(before, f.permission()?, &[ReadQuery::Received(received)])
}

pub async fn revoked_traffic(mut f: Real) -> Result<()> {
    first(&mut f).await?;
    revoke(&f).await?;
    let count = f.relay.log.mark();
    f.company.sync(Outcome::Revoked).await?;
    f.relay.log.quiet_since(count)?;
    f.company.crash_restart().await?;
    f.company.sync(Outcome::Revoked).await?;
    f.relay.log.quiet_since(count)
}

pub async fn terminal_expiry(mut f: Real) -> Result<()> {
    let use_by = share_once_first(&mut f).await?;
    check_expired(&f.company, use_by).await?;
    wait_until(f.ask_by()? + TimeDelta::milliseconds(25)).await?;
    let before = f.relay.log.mark();
    f.company.sync(Outcome::PermissionExpired).await?;
    f.relay.log.terminal_read_since(before)?;
    let count = f.relay.log.mark();
    f.company.crash_restart().await?;
    f.company.empty(HeldState::Expired).await?;
    f.company.text_removed(&[FIRST])?;
    f.company.sync(Outcome::PermissionExpired).await?;
    f.relay.log.quiet_since(count)
}

async fn before_deadline(company: &Company, deadline: DateTime<Utc>) -> Result<()> {
    wait_until(deadline - TimeDelta::milliseconds(250)).await?;
    if Utc::now() >= deadline {
        return Err(
            FixtureError::new("fixture reached useBy before its active-state probe").into(),
        );
    }
    company.same_answer(V1, deadline).await
}
