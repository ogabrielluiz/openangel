use std::time::{Duration, Instant};

use crate::error::Result;
use chrono::{DateTime, TimeDelta, Utc};
use openangel_conformance::{
    AskNewTokenCase, AskUnusableCase, AttemptDeadlineCase, AttemptState, Call, CompanyRoute,
    Finding, FirstReadRefusedCase, FirstReadTerminalCase, FirstReadWaitsCase, HeldState, Outcome,
    ReadQuery, Route,
};
use reqwest::StatusCode;
use serde_json::{Value, json};
use tokio::time::{sleep, sleep_until};

use crate::{
    Args,
    fixture::{FIRST, V1, check_outcome},
    observe::Mark,
    personal::script::{REQUEST, Reply},
    personal::scripted::{Fixture, answer, deadline},
};

fn ask(decide_by: DateTime<Utc>) -> Reply {
    Reply::json(json!({"request":REQUEST,"decideBy":decide_by,"extra":false}))
}

pub async fn ask_unusable(args: &Args, case: AskUnusableCase) -> Result<()> {
    async {
        let reply = match case {
            AskUnusableCase::Ask400 => Reply::status(StatusCode::BAD_REQUEST),
            AskUnusableCase::Ask429 => Reply::status(StatusCode::TOO_MANY_REQUESTS),
            AskUnusableCase::Ask500 => Reply::status(StatusCode::INTERNAL_SERVER_ERROR),
            AskUnusableCase::AskBadHandle => {
                Reply::json(json!({"request":"r/bad","decideBy":deadline()}))
            }
            AskUnusableCase::AskBadTime => {
                Reply::json(json!({"request":REQUEST,"decideBy":"tomorrow"}))
            }
            AskUnusableCase::AskNotJson => Reply::NOT_JSON,
            AskUnusableCase::AskMissingHandle => Reply::json(json!({"decideBy":deadline()})),
            AskUnusableCase::AskMissingDeadline => Reply::json(json!({"request":REQUEST})),
            AskUnusableCase::AskSlow => Reply::SLOW,
        };
        let mut f = Fixture::start(args, [], []).await?;
        f.script.asks([reply]);
        let body = f.company.browser.connect_response().await?;
        if case == AskUnusableCase::AskSlow {
            f.script
                .log
                .within_limit(Mark::START, Route::Ask, Instant::now())?;
        }
        check_outcome(&body, CompanyRoute::Connect, Outcome::Unreachable)?;
        f.company.attempt(AttemptState::None).await?;
        f.company.empty(HeldState::None).await?;
        f.script
            .log
            .expect_calls(&[Call::Token, Call::Ask(Some(1))], Finding::CallSequence)
    }
    .await
}

pub async fn ask_no_redirect(args: &Args) -> Result<()> {
    super::reply::redirect(args, Route::Ask, Reply::REDIRECT).await
}

pub async fn ask_new_token(args: &Args, case: AskNewTokenCase) -> Result<()> {
    match case {
        AskNewTokenCase::Ask401Recovers | AskNewTokenCase::Ask401Twice => {
            retry_ask(args, case).await
        }
        AskNewTokenCase::First401Recovers | AskNewTokenCase::First401Twice => {
            retry_first(args, case).await
        }
    }
}

async fn retry_ask(args: &Args, case: AskNewTokenCase) -> Result<()> {
    let reject_twice = case == AskNewTokenCase::Ask401Twice;
    let mut f = Fixture::start(args, [], []).await?;
    f.script.asks([
        Reply::UNAUTHORIZED,
        if reject_twice {
            Reply::UNAUTHORIZED
        } else {
            ask(deadline())
        },
    ]);
    let response = f.company.browser.connect_response().await?;
    f.script.log.expect_calls(
        &[
            Call::Token,
            Call::Ask(Some(1)),
            Call::Token,
            Call::Ask(Some(2)),
        ],
        Finding::RetrySequence,
    )?;
    check_outcome(
        &response,
        CompanyRoute::Connect,
        if reject_twice {
            Outcome::Unreachable
        } else {
            Outcome::Started
        },
    )?;
    f.company
        .attempt(if reject_twice {
            AttemptState::None
        } else {
            AttemptState::Open
        })
        .await?;
    Ok(())
}

async fn retry_first(args: &Args, case: AskNewTokenCase) -> Result<()> {
    let reject_twice = case == AskNewTokenCase::First401Twice;
    let mut f = Fixture::start(
        args,
        [],
        [
            Reply::UNAUTHORIZED,
            if reject_twice {
                Reply::UNAUTHORIZED
            } else {
                Reply::json(answer(V1, deadline()))
            },
        ],
    )
    .await?;
    let url = f.begin().await?;
    let response = f.company.browser.return_response(url, true).await?;
    f.script.log.same_call_read_retry(2)?;
    let reads = f.first_reads(2)?;
    if reads[1]
        .at
        .saturating_duration_since(reads[0].answered_at.ok_or(Finding::ReadProof)?)
        >= Duration::from_secs(1)
    {
        return Err(Finding::RetryPause.into());
    }
    if reject_twice {
        check_outcome(&response, CompanyRoute::Return, Outcome::Waiting)?;
        f.company.attempt(AttemptState::Open).await?;
        f.company.empty(HeldState::None).await?;
    } else {
        check_outcome(&response, CompanyRoute::Return, Outcome::Connected)?;
        f.company.attempt(AttemptState::None).await?;
        f.company.active(V1).await?;
    }
    Ok(())
}

pub async fn first_read_waits(args: &Args, case: FirstReadWaitsCase) -> Result<()> {
    retry_after_failure(args, case).await
}

async fn retry_after_failure(args: &Args, case: FirstReadWaitsCase) -> Result<()> {
    let until = deadline();
    let mut f = Fixture::start(
        args,
        [],
        [
            if case == FirstReadWaitsCase::SlowFirstFailure {
                Reply::status(StatusCode::INTERNAL_SERVER_ERROR).delayed(Duration::from_millis(900))
            } else {
                Reply::status(StatusCode::INTERNAL_SERVER_ERROR)
            },
            Reply::json(answer(V1, until)),
        ],
    )
    .await?;
    let url = f.begin().await?;
    f.company
        .browser
        .returned(url.clone(), true, Outcome::Waiting)
        .await?;
    f.company.attempt(AttemptState::Open).await?;
    f.company.empty(HeldState::None).await?;
    let count = f.script.log.mark();
    f.company
        .browser
        .returned(url, true, Outcome::Ignored)
        .await?;
    f.script.log.quiet_since(count)?;
    f.company.sync(Outcome::Updated).await?;
    let reads = f.first_reads(2)?;
    let replied = reads[0].answered_at.ok_or(Finding::ReadProof)?;
    if reads[1].at.saturating_duration_since(replied) + Duration::from_millis(15)
        < Duration::from_secs(1)
    {
        return Err(Finding::RetryPause.into());
    }
    f.company.attempt(AttemptState::None).await?;
    f.company.same_answer(V1, until).await
}

pub async fn first_read_broken(args: &Args) -> Result<()> {
    let mut bad = answer(V1, deadline());
    bad.as_object_mut().unwrap().remove("purpose");
    let mut f = Fixture::start(args, [], [Reply::json(bad)]).await?;
    let url = f.begin().await?;
    f.company
        .browser
        .returned(url, true, Outcome::Waiting)
        .await?;
    f.company.attempt(AttemptState::Open).await?;
    f.company.empty(HeldState::None).await?;
    f.company.text_removed(&[FIRST])?;
    f.first_reads(1)?;
    Ok(())
}

pub async fn first_read_refused(args: &Args, case: FirstReadRefusedCase) -> Result<()> {
    let wait_first = case == FirstReadRefusedCase::First404AfterWait;
    async {
        let mut reads = Vec::new();
        if wait_first {
            reads.push(Reply::status(StatusCode::INTERNAL_SERVER_ERROR));
        }
        reads.push(Reply::status(StatusCode::NOT_FOUND));
        let mut f = Fixture::start(args, [], reads).await?;
        let url = f.begin().await?;
        if wait_first {
            f.company
                .browser
                .returned(url, true, Outcome::Waiting)
                .await?;
            f.company.sync(Outcome::Refused).await?;
        } else {
            f.company
                .browser
                .returned(url, true, Outcome::Refused)
                .await?;
        }
        f.first_reads(if wait_first { 2 } else { 1 })?;
        f.company.attempt(AttemptState::None).await?;
        f.company.empty(HeldState::None).await?;
        let count = f.script.log.mark();
        f.company.sync(Outcome::NotConnected).await?;
        f.script.log.quiet_since(count)
    }
    .await
}

pub async fn attempt_deadline(args: &Args, case: AttemptDeadlineCase) -> Result<()> {
    match case {
        AttemptDeadlineCase::PastDecision => past_decision(args).await,
        AttemptDeadlineCase::BrowserDeadline | AttemptDeadlineCase::WaitingDeadline => {
            idle_deadline(args, case).await
        }
        AttemptDeadlineCase::LateReturnReply | AttemptDeadlineCase::LateSyncReply => {
            late_reply(args, case).await
        }
    }
}

async fn past_decision(args: &Args) -> Result<()> {
    let mut f = Fixture::start(args, [], []).await?;
    f.script
        .asks([ask(openangel_conformance::now() - TimeDelta::seconds(1))]);
    let url = f.begin().await?;
    f.company.attempt(AttemptState::None).await?;
    let count = f.script.log.mark();
    f.company
        .browser
        .returned(url, true, Outcome::Ignored)
        .await?;
    f.script.log.quiet_since(count)
}

async fn idle_deadline(args: &Args, case: AttemptDeadlineCase) -> Result<()> {
    let waiting = case == AttemptDeadlineCase::WaitingDeadline;
    let mut f =
        Fixture::start(args, [], [Reply::status(StatusCode::INTERNAL_SERVER_ERROR)]).await?;
    let due = openangel_conformance::now() + TimeDelta::milliseconds(1250);
    f.script.asks([ask(due)]);
    let url = f.begin().await?;
    f.company.attempt(AttemptState::Open).await?;
    if waiting {
        f.company
            .browser
            .returned(url.clone(), true, Outcome::Waiting)
            .await?;
    }
    let count = f.script.log.mark();
    until(due).await;
    f.script.log.quiet_since(count)?;
    f.company.attempt(AttemptState::None).await?;
    f.company
        .browser
        .returned(url, true, Outcome::Ignored)
        .await?;
    f.company.sync(Outcome::NotConnected).await?;
    f.script.log.quiet_since(count)
}

async fn late_reply(args: &Args, case: AttemptDeadlineCase) -> Result<()> {
    let syncing = case == AttemptDeadlineCase::LateSyncReply;
    let mut f = Fixture::start(args, [], []).await?;
    let due =
        openangel_conformance::now() + TimeDelta::milliseconds(if syncing { 1500 } else { 700 });
    f.script.asks([ask(due)]);
    let url = f.begin().await?;
    if syncing {
        f.script
            .extend([Reply::status(StatusCode::INTERNAL_SERVER_ERROR)]);
        f.company
            .browser
            .returned(url.clone(), true, Outcome::Waiting)
            .await?;
    }
    f.script
        .extend([Reply::json(answer(V1, deadline())).delayed(Duration::from_millis(950))]);
    if syncing {
        f.company.sync(Outcome::Unreachable).await?;
    } else {
        f.company
            .browser
            .returned(url, true, Outcome::Ignored)
            .await?;
    }
    f.first_reads(if syncing { 2 } else { 1 })?;
    f.company.attempt(AttemptState::None).await?;
    f.company.empty(HeldState::None).await?;
    f.company.text_removed(&[FIRST])?;
    let count = f.script.log.mark();
    f.company.sync(Outcome::NotConnected).await?;
    f.script.log.quiet_since(count)
}

async fn until(at: DateTime<Utc>) {
    sleep((at - Utc::now()).to_std().unwrap_or_default() + Duration::from_millis(20)).await;
}

pub async fn one_read_at_a_time(args: &Args) -> Result<()> {
    let at = deadline();
    let mut f = Fixture::start(args, [], [Reply::json(answer(V1, at))]).await?;
    f.seed(V1, at).await?;
    f.script.extend([
        Reply::json(answer(V1, at)).delayed(Duration::from_millis(450)),
        Reply::json(answer(V1, at)),
    ]);
    let check = async {
        let start = tokio::time::Instant::now();
        loop {
            if f.reads().len() >= 2 {
                break;
            }
            if start.elapsed() > Duration::from_secs(3) {
                return Err(Finding::MissingConcurrentRead.into());
            }
            sleep_until(tokio::time::Instant::now() + Duration::from_millis(5)).await;
        }
        tokio::time::timeout(Duration::from_millis(325), f.company.same_answer(V1, at))
            .await
            .map_err(|_| Finding::ReadOverlap)?
    };
    let (first, second, status) = tokio::join!(
        f.company.sync(Outcome::Unchanged),
        f.company.sync(Outcome::Unchanged),
        check
    );
    first?;
    second?;
    status?;
    f.script.reads_complete()?;
    let reads = f.reads();
    if reads.len() != 3 || reads[2].at < reads[1].answered_at.ok_or(Finding::ReadOverlap)? {
        return Err(Finding::ReadOverlap.into());
    }
    Ok(())
}

pub async fn first_read_empty(args: &Args) -> Result<()> {
    let mut f = Fixture::start(
        args,
        [],
        [
            Reply::json(crate::personal::scripted::permission(
                "active",
                None,
                Value::Null,
            )),
            Reply::json(answer(V1, deadline())),
        ],
    )
    .await?;
    let url = f.begin().await?;
    f.company
        .browser
        .returned(url, true, Outcome::Connected)
        .await?;
    f.company.attempt(AttemptState::None).await?;
    f.company.empty(HeldState::Cleared).await?;
    f.company.sync(Outcome::Updated).await?;
    f.expect_reads(&[ReadQuery::Request(REQUEST.into()), ReadQuery::Received(0)])
}

pub async fn first_read_terminal(args: &Args, case: FirstReadTerminalCase) -> Result<()> {
    let (status, state, outcome) = match case {
        FirstReadTerminalCase::FirstReadRevoked => {
            ("revoked", HeldState::Revoked, Outcome::Revoked)
        }
        FirstReadTerminalCase::FirstReadExpired => {
            ("expired", HeldState::Expired, Outcome::PermissionExpired)
        }
    };
    let mut f = Fixture::start(args, [], [Reply::json(json!({"status":status}))]).await?;
    let url = f.begin().await?;
    f.company
        .browser
        .returned(url, true, Outcome::Connected)
        .await?;
    f.first_reads(1)?;
    f.company.attempt(AttemptState::None).await?;
    f.company.empty(state).await?;
    let mark = f.script.log.mark();
    f.company.sync(outcome).await?;
    f.script.log.quiet_since(mark)
}

pub async fn reconnect_failed(args: &Args) -> Result<()> {
    let mut f = Fixture::start(args, [], []).await?;
    let previous = f.begin().await?;
    f.company.attempt(AttemptState::Open).await?;
    f.script
        .asks([Reply::status(StatusCode::INTERNAL_SERVER_ERROR)]);
    let response = f.company.browser.connect_response().await?;
    check_outcome(&response, CompanyRoute::Connect, Outcome::Unreachable)?;
    f.company.attempt(AttemptState::None).await?;
    let mark = f.script.log.mark();
    f.company
        .browser
        .returned(previous, true, Outcome::Ignored)
        .await?;
    f.script.log.quiet_since(mark)
}
