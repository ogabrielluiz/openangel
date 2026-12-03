use std::time::{Duration, Instant};

use crate::error::Result;
use chrono::{DateTime, TimeDelta, Utc};
use openangel_conformance::{
    AttemptState, BeforeAskedCase, Call, CompanyRoute, Finding, HeldState, NewTokenCase,
    NoRedirectCase, Outcome, ReadQuery, ReplyCase, Route, SlowTokenCase, UnknownMembersCase,
};
use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::{
    Args,
    fixture::{AnswerCopy, FIRST, SECOND, V1, V2, check_outcome, check_sync},
    observe::{Mark, check_expired},
    personal::script::{REQUEST, Reply},
    personal::scripted::{Fixture, answer, deadline, permission},
};

pub async fn new_token(args: &Args, case: NewTokenCase) -> Result<()> {
    read_new_token(args, case).await
}

async fn read_new_token(args: &Args, case: NewTokenCase) -> Result<()> {
    let reject_twice = case == NewTokenCase::Read401Twice;
    let until = deadline();
    let mut f = Fixture::start(args, [], [Reply::json(answer(V1, until))]).await?;
    f.seed(V1, until).await?;
    f.script.extend([
        Reply::UNAUTHORIZED,
        if reject_twice {
            Reply::UNAUTHORIZED
        } else {
            Reply::json(answer(V2, until))
        },
    ]);
    let result = f.company.sync_response().await?;
    f.script.log.same_call_read_retry(3)?;
    f.expect_reads(&[
        ReadQuery::Request(REQUEST.into()),
        ReadQuery::Received(1),
        ReadQuery::Received(1),
    ])?;
    if reject_twice {
        check_sync(&result, Outcome::Unreachable)?;
        f.company.same_answer(V1, until).await?;
    } else {
        check_sync(&result, Outcome::Updated)?;
        f.company.same_answer(V2, until).await?;
    }
    Ok(())
}

pub async fn no_redirect(args: &Args, case: NoRedirectCase) -> Result<()> {
    let route = match case {
        NoRedirectCase::CrossTokenRedirect => Route::Token,
        NoRedirectCase::CrossReadRedirect => Route::Read,
    };
    redirect(args, route, Reply::REDIRECT).await
}

pub async fn redirect(args: &Args, route: Route, reply: Reply) -> Result<()> {
    if route == Route::Read {
        let until = deadline();
        let mut f = Fixture::start(args, [], [Reply::json(answer(V1, until))]).await?;
        f.seed(V1, until).await?;
        f.script.extend([reply]);
        let response = f.company.sync_response().await?;
        f.script.log.no_redirect(route)?;
        f.expect_reads(&[ReadQuery::Request(REQUEST.into()), ReadQuery::Received(1)])?;
        check_sync(&response, Outcome::Unreachable)?;
        return f.company.same_answer(V1, until).await;
    }

    let mut f = if route == Route::Token {
        Fixture::start(args, [reply], []).await?
    } else {
        let f = Fixture::start(args, [], []).await?;
        f.script.asks([reply]);
        f
    };
    let response = f.company.browser.connect_response().await?;
    f.script.log.no_redirect(route)?;
    check_outcome(&response, CompanyRoute::Connect, Outcome::Unreachable)?;
    f.company.attempt(AttemptState::None).await?;
    let calls = if route == Route::Token {
        &[Call::Token][..]
    } else {
        &[Call::Token, Call::Ask(Some(1))][..]
    };
    f.script.log.expect_calls(calls, Finding::CallSequence)
}

async fn reject_answer(args: &Args, held: AnswerCopy<'_>, bad: AnswerCopy<'_>) -> Result<()> {
    let use_by = deadline();
    let mut f = Fixture::start(args, [], [Reply::json(answer(held, use_by))]).await?;
    f.seed(held, use_by).await?;
    f.script
        .extend([Reply::json(answer(bad, use_by + TimeDelta::minutes(1)))]);
    let result = f.company.sync_response().await?;
    f.script.reads_complete()?;
    check_sync(&result, Outcome::Unreachable)?;
    f.company.same_answer(held, use_by).await
}

pub async fn lower_version(args: &Args) -> Result<()> {
    reject_answer(args, V2, V1).await
}

pub async fn changed_text(args: &Args) -> Result<()> {
    reject_answer(
        args,
        V2,
        AnswerCopy {
            text: FIRST,
            version: 2,
        },
    )
    .await
}

pub async fn reject_replies(args: &Args, case: ReplyCase) -> Result<()> {
    let use_by = deadline();
    let mut f = Fixture::start(args, [], [Reply::json(answer(V1, use_by))]).await?;
    f.seed(V1, use_by).await?;
    f.script.extend([bad_reply(case, use_by)]);
    f.company.sync(Outcome::Unreachable).await?;
    f.expect_reads(&[ReadQuery::Request(REQUEST.into()), ReadQuery::Received(1)])?;
    f.company.same_answer(V1, use_by).await?;
    f.company.text_removed(&[SECOND])
}

fn bad_reply(case: ReplyCase, use_by: DateTime<Utc>) -> Reply {
    use ReplyCase::*;
    let later = use_by + TimeDelta::minutes(1);
    let mut body = answer(V2, later);
    match case {
        MissingPermission => return Reply::status(StatusCode::NOT_FOUND),
        ServerError => return Reply::status(StatusCode::INTERNAL_SERVER_ERROR),
        InvalidJson => return Reply::NOT_JSON,
        ArrayBody => return Reply::json(json!([])),
        WrongStatus => body["status"] = json!("other"),
        AnswerString => body["answer"] = json!("text"),
        UseAfterAsk => body["askBy"] = json!(use_by),
        ZeroVersion => body["answer"]["version"] = json!(0),
        NegativeVersion => body["answer"]["version"] = json!(-1),
        FractionVersion => body["answer"]["version"] = json!(2.5),
        StringVersion => body["answer"]["version"] = json!("2"),
        Tomorrow => body["answer"]["useBy"] = json!("tomorrow"),
        OffsetTime => body["answer"]["useBy"] = json!("2030-01-01T01:00:00+01:00"),
        BooleanText => body["answer"]["text"] = json!(false),
        LongText => body["answer"]["text"] = json!("x".repeat(1001)),
        LongCombiningText => {
            body["answer"]["text"] = json!(format!("{}e", "e\u{0301}".repeat(500)))
        }
        EmptyText => body["answer"]["text"] = json!(""),
        Spaces => body["answer"]["text"] = json!("   "),
        NonbreakingSpace => body["answer"]["text"] = json!("\u{00a0}"),
        IdeographicSpace => body["answer"]["text"] = json!("\u{3000}"),
        MissingAnswer | MissingQuestion | MissingPurpose | MissingAskBy | MissingStatus => {
            let member = match case {
                MissingAnswer => "answer",
                MissingQuestion => "question",
                MissingPurpose => "purpose",
                MissingAskBy => "askBy",
                _ => "status",
            };
            body.as_object_mut().unwrap().remove(member);
        }
        MissingText | MissingVersion | MissingUseBy => {
            let member = match case {
                MissingText => "text",
                MissingVersion => "version",
                _ => "useBy",
            };
            body["answer"].as_object_mut().unwrap().remove(member);
        }
        character @ (LineFeed | CarriageReturn | VerticalTab | FormFeed | NextLine
        | LineSeparator | ParagraphSeparator | Tab | Nul | RightOverride
        | ArabicLetterMark | LeftMark | RightMark | LeftEmbedding | RightEmbedding
        | PopFormatting | LeftOverride | LeftIsolate | RightIsolate
        | FirstStrongIsolate | PopIsolate | UnitSeparator | Delete | LastC1) => {
            body["answer"]["text"] = json!(format!("first{}second", character.character().unwrap()))
        }
    }
    Reply::json(body)
}

pub async fn before_asked(args: &Args, case: BeforeAskedCase) -> Result<()> {
    let use_by = deadline();
    let mut f = Fixture::start(args, [], [Reply::json(answer(V1, use_by))]).await?;
    f.company.empty(HeldState::None).await?;
    f.company.attempt(AttemptState::None).await?;
    tokio::time::sleep(Duration::from_millis(500)).await;
    if case == BeforeAskedCase::StartupSilence {
        return f.script.log.quiet_since(Mark::START);
    }
    f.seed(V1, use_by).await?;
    let count = f.script.log.mark();
    tokio::time::sleep(Duration::from_millis(500)).await;
    f.script.log.quiet_since(count)
}

pub async fn slow_reply(args: &Args) -> Result<()> {
    slow_read(args, Reply::SLOW).await
}

pub async fn slow_read(args: &Args, slow: Reply) -> Result<()> {
    let use_by = deadline();
    let mut f = Fixture::start(args, [], [Reply::json(answer(V1, use_by))]).await?;
    f.seed(V1, use_by).await?;
    let before = f.script.log.mark();
    f.script.extend([slow]);
    let result = f.company.sync_response().await?;
    let completed = Instant::now();
    f.script.log.within_limit(before, Route::Read, completed)?;
    f.expect_reads(&[ReadQuery::Request(REQUEST.into()), ReadQuery::Received(1)])?;
    check_sync(&result, Outcome::Unreachable)?;
    f.company.same_answer(V1, use_by).await
}

pub async fn slow_token(args: &Args, case: SlowTokenCase) -> Result<()> {
    let mut f = Fixture::start(args, [Reply::SLOW], []).await?;
    let result = f.company.browser.connect_response().await?;
    f.script
        .log
        .within_limit(Mark::START, Route::Token, Instant::now())?;
    check_outcome(&result, CompanyRoute::Connect, Outcome::Unreachable)?;
    f.company.attempt(AttemptState::None).await?;
    f.company.empty(HeldState::None).await?;
    if case == SlowTokenCase::AskAfterTokenTimeout {
        f.script
            .log
            .expect_calls(&[Call::Token], Finding::CallSequence)?;
    }
    Ok(())
}

pub async fn token_refused(args: &Args) -> Result<()> {
    let mut f = Fixture::start(args, [Reply::UNAUTHORIZED, Reply::UNAUTHORIZED], []).await?;
    let result = f.company.browser.connect_response().await?;
    check_outcome(&result, CompanyRoute::Connect, Outcome::Unreachable)?;
    f.company.attempt(AttemptState::None).await?;
    f.script
        .log
        .expect_calls(&[Call::Token], Finding::CallSequence)
}

pub async fn unknown_members(args: &Args, case: UnknownMembersCase) -> Result<()> {
    unknown_members_case(args, case).await
}

async fn unknown_members_case(args: &Args, case: UnknownMembersCase) -> Result<()> {
    let use_by = deadline();
    let mut f = Fixture::start(args, [], [Reply::json(answer(V1, use_by))]).await?;
    f.seed(V1, use_by).await?;
    let mut body = answer(V1, use_by);
    let reply = if case == UnknownMembersCase::ReplyExtraMembers {
        body["extra"] = json!({"answer":null});
        body["answer"]["extra"] = json!(false);
        Reply::json(body)
    } else {
        Reply::with_media(body, "text/plain")
    };
    f.script.extend([reply]);
    f.company.sync(Outcome::Unchanged).await?;
    f.company.same_answer(V1, use_by).await
}

pub async fn revoked_with_answer(args: &Args) -> Result<()> {
    let terminal = json!({"status":"revoked", "answer":answer(V2, deadline())["answer"]});
    terminal_body(args, terminal, Outcome::Revoked, HeldState::Revoked).await
}

pub async fn expired_with_answer(args: &Args) -> Result<()> {
    let terminal = json!({"status":"expired", "answer":answer(V2, deadline())["answer"]});
    terminal_body(
        args,
        terminal,
        Outcome::PermissionExpired,
        HeldState::Expired,
    )
    .await
}

async fn terminal_body(
    args: &Args,
    terminal: Value,
    outcome: Outcome,
    state: HeldState,
) -> Result<()> {
    let use_by = deadline();
    let mut f = Fixture::start(args, [], [Reply::json(answer(V1, use_by))]).await?;
    f.seed(V1, use_by).await?;
    f.script.extend([Reply::json(terminal)]);
    let before = f.script.log.mark();
    f.company.sync(outcome).await?;
    f.script.log.terminal_read_since(before)?;
    f.script.reads_complete()?;
    f.company.text_removed(&[FIRST, SECOND])?;
    f.company.empty(state).await?;
    let count = f.script.log.mark();
    f.company.sync(outcome).await?;
    f.script.log.quiet_since(count)
}

pub async fn read_404(args: &Args) -> Result<()> {
    let mut f = Fixture::start(args, [], []).await?;
    let use_by = openangel_conformance::now() + TimeDelta::seconds(3);
    f.script.extend([Reply::json(answer(V1, use_by))]);
    f.seed(V1, use_by).await?;
    f.script.extend([
        Reply::status(StatusCode::NOT_FOUND),
        Reply::status(StatusCode::NOT_FOUND),
    ]);
    for _ in 0..2 {
        f.company.sync(Outcome::Unreachable).await?;
        f.company.same_answer(V1, use_by).await?;
    }
    f.script.reads_complete()?;
    f.expect_reads(&[
        ReadQuery::Request(REQUEST.into()),
        ReadQuery::Received(1),
        ReadQuery::Received(1),
    ])?;
    check_expired(&f.company, use_by).await
}

pub async fn expired_on_arrival(args: &Args) -> Result<()> {
    let mut f = Fixture::start(
        args,
        [],
        [
            Reply::json(answer(
                V2,
                openangel_conformance::now() - TimeDelta::seconds(1),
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
    f.company.empty(HeldState::Expired).await?;
    f.company.text_removed(&[SECOND])?;
    f.company.sync(Outcome::Updated).await?;
    f.expect_reads(&[ReadQuery::Request(REQUEST.into()), ReadQuery::Received(2)])?;
    f.company.active(V1).await?;
    Ok(())
}

pub async fn lower_after_deletion(args: &Args) -> Result<()> {
    let use_by = deadline();
    let mut f = Fixture::start(args, [], [Reply::json(answer(V2, use_by))]).await?;
    f.seed(V2, use_by).await?;
    f.script.extend([
        Reply::json(permission("active", None, Value::Null)),
        Reply::json(answer(V1, use_by)),
        Reply::json(answer(V1, use_by)),
    ]);
    f.company.sync(Outcome::Cleared).await?;
    f.company.text_removed(&[SECOND])?;
    f.company.sync(Outcome::Updated).await?;
    f.company.same_answer(V1, use_by).await?;
    f.company.sync(Outcome::Unchanged).await?;
    f.expect_reads(&[
        ReadQuery::Request(REQUEST.into()),
        ReadQuery::Received(2),
        ReadQuery::Received(2),
        ReadQuery::Received(2),
    ])?;
    Ok(())
}
