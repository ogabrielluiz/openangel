use std::time::Duration;

use crate::error::Result;
use chrono::TimeDelta;
use openangel_conformance::{
    AttemptState, Call, CompanyRoute, ConnectedWithoutAnswerCase, Finding, HeldState,
    IdentifierSizeCase, Outcome, PermissiveLineCase, ReadQuery, Route, SameOriginRedirectCase,
    TimeField, TimeForm, now, utc_time,
};
use reqwest::StatusCode;
use serde_json::{Value, json};

use crate::{
    Args,
    fixture::{AnswerCopy, V1, V2, check_outcome},
    observe::{Mark, check_expired},
    personal::{
        real::Real,
        script::{REQUEST, Reply},
        scripted::{Fixture, answer, deadline, permission},
    },
};

pub async fn time_form(args: &Args, field: TimeField, form: TimeForm) -> Result<()> {
    let baseline = chrono::DateTime::from_timestamp(
        deadline().timestamp(),
        if form == TimeForm::ThreeDigits {
            0
        } else {
            250_000_000
        },
    )
    .unwrap();
    let input = form.write(baseline + TimeDelta::minutes(1));
    let mut f = Fixture::start(args, [], []).await?;
    if field == TimeField::DecideBy {
        f.script
            .asks([Reply::json(json!({"request":REQUEST,"decideBy":input}))]);
        let response = f.company.browser.connect_response().await?;
        if form.valid() {
            check_outcome(&response, CompanyRoute::Connect, Outcome::Started)?;
            f.company.attempt(AttemptState::Open).await
        } else {
            check_outcome(&response, CompanyRoute::Connect, Outcome::Unreachable)?;
            f.company.attempt(AttemptState::None).await
        }
    } else {
        f.script.extend([Reply::json(answer(V1, baseline))]);
        f.seed(V1, baseline).await?;
        let mut body = answer(V2, baseline);
        let use_by = if field == TimeField::UseBy {
            body["answer"]["useBy"] = json!(input);
            if form.valid() {
                utc_time(&input).map_err(crate::error::FixtureError::new)?
            } else {
                baseline
            }
        } else {
            body["askBy"] = json!(input);
            baseline
        };
        f.script.extend([Reply::json(body)]);
        if form.valid() {
            f.company.sync(Outcome::Updated).await?;
            f.company.same_answer(V2, use_by).await?;
        } else {
            f.company.sync(Outcome::Unreachable).await?;
            f.company.same_answer(V1, baseline).await?;
        }
        f.expect_reads(&[ReadQuery::Request(REQUEST.into()), ReadQuery::Received(1)])
    }
}

pub async fn waiting_over(args: &Args) -> Result<()> {
    let until = deadline();
    let mut f = Fixture::start(args, [], [Reply::json(answer(V1, until))]).await?;
    f.seed(V1, until).await?;
    f.script.extend([Reply::json(json!({"status":"revoked"}))]);
    f.company.sync(Outcome::Revoked).await?;
    let next = "r_next";
    let next_id = "p_next";
    f.script
        .asks([Reply::json(json!({"request":next,"decideBy":deadline()}))]);
    if f.company.browser.connect().await? != next {
        return Err(Finding::GoTo.into());
    }
    let before = f.script.log.mark();
    f.company.sync(Outcome::Revoked).await?;
    f.script.log.quiet_since(before)?;
    let url = f.company.browser.return_url(next, next_id)?;
    f.script.extend([
        Reply::status(StatusCode::INTERNAL_SERVER_ERROR),
        Reply::json(answer(V1, until)),
    ]);
    f.company
        .browser
        .returned(url, true, Outcome::Waiting)
        .await?;
    f.company.empty(HeldState::Revoked).await?;
    f.company.sync(Outcome::Updated).await?;
    f.script.log.reads_since(
        before,
        next_id,
        &[
            ReadQuery::Request(next.into()),
            ReadQuery::Request(next.into()),
        ],
    )?;
    f.company.same_answer(V1, until).await
}

pub async fn connected_without_answer(args: &Args, case: ConnectedWithoutAnswerCase) -> Result<()> {
    let mut f = Fixture::start(args, [], []).await?;
    let use_by = now() + TimeDelta::seconds(1);
    let state = if case == ConnectedWithoutAnswerCase::ConnectCleared {
        f.script
            .extend([Reply::json(permission("active", None, Value::Null))]);
        let url = f.begin().await?;
        f.company
            .browser
            .returned(url, true, Outcome::Connected)
            .await?;
        HeldState::Cleared
    } else {
        f.script.extend([Reply::json(answer(V1, use_by))]);
        f.seed(V1, use_by).await?;
        check_expired(&f.company, use_by).await?;
        HeldState::Expired
    };
    let count = f.script.log.mark();
    let response = f.company.browser.connect_response().await?;
    check_outcome(&response, CompanyRoute::Connect, Outcome::Connected)?;
    f.company.empty(state).await?;
    f.script.log.quiet_since(count)
}

pub async fn refused_origin(mut f: Real) -> Result<()> {
    check_outcome(
        &f.company.browser.connect_response().await?,
        CompanyRoute::Connect,
        Outcome::Unreachable,
    )?;
    f.company.attempt(AttemptState::None).await?;
    f.relay.log.quiet_since(Mark::START)
}

pub async fn same_redirect(args: &Args, case: SameOriginRedirectCase) -> Result<()> {
    let route = match case {
        SameOriginRedirectCase::SameTokenRedirect => Route::Token,
        SameOriginRedirectCase::SameAskRedirect => Route::Ask,
        SameOriginRedirectCase::SameReadRedirect => Route::Read,
    };
    super::reply::redirect(args, route, Reply::SAME_REDIRECT).await
}

pub async fn slow_body(args: &Args) -> Result<()> {
    super::reply::slow_read(args, Reply::DRIP).await
}

pub async fn permissive_line(args: &Args, case: PermissiveLineCase) -> Result<()> {
    let use_by = deadline();
    let mut f = Fixture::start(args, [], [Reply::json(answer(V1, use_by))]).await?;
    f.seed(V1, use_by).await?;
    let text = match case {
        PermissiveLineCase::AstralLimit => "🍜".repeat(1000),
        PermissiveLineCase::CombiningLimit => "e\u{0301}".repeat(500),
        PermissiveLineCase::ZeroWidthSpace => "before\u{200b}after".into(),
        PermissiveLineCase::OtherQuestionAndPurpose => V2.text.into(),
    };
    let copy = AnswerCopy {
        text: &text,
        version: 2,
    };
    let mut body = answer(copy, use_by);
    if case == PermissiveLineCase::OtherQuestionAndPurpose {
        body["question"] = json!("A different question?");
        body["purpose"] = json!("A different purpose");
    }
    f.script.extend([Reply::json(body)]);
    f.company.sync(Outcome::Updated).await?;
    f.script.reads_complete()?;
    f.company.same_answer(copy, use_by).await
}

pub async fn identifier_size(args: &Args, case: IdentifierSizeCase) -> Result<()> {
    let mut f = Fixture::start(args, [], []).await?;
    let handle = "r".repeat(if case == IdentifierSizeCase::AskHandle129 {
        129
    } else {
        128
    });
    let id = "p".repeat(
        if matches!(
            case,
            IdentifierSizeCase::AskExtraId129 | IdentifierSizeCase::ReturnPermission129
        ) {
            129
        } else {
            128
        },
    );
    let mut body = json!({"request":handle,"decideBy":deadline()});
    if matches!(
        case,
        IdentifierSizeCase::AskExtraId128 | IdentifierSizeCase::AskExtraId129
    ) {
        body["permission"] = json!(id);
    }
    f.script.asks([Reply::json(body)]);
    if case == IdentifierSizeCase::AskHandle129 {
        check_outcome(
            &f.company.browser.connect_response().await?,
            CompanyRoute::Connect,
            Outcome::Unreachable,
        )?;
        return f.company.attempt(AttemptState::None).await;
    }
    if f.company.browser.connect().await? != handle {
        return Err(Finding::GoTo.into());
    }
    f.company.attempt(AttemptState::Open).await?;
    match case {
        IdentifierSizeCase::ReturnIds128 => {
            let use_by = deadline();
            f.script.extend([Reply::json(answer(V1, use_by))]);
            f.company
                .browser
                .returned(
                    f.company.browser.return_url(&handle, &id)?,
                    true,
                    Outcome::Connected,
                )
                .await?;
            f.script
                .log
                .reads_since(Mark::START, &id, &[ReadQuery::Request(handle)])?;
            f.company.same_answer(V1, use_by).await
        }
        IdentifierSizeCase::ReturnHandle129 | IdentifierSizeCase::ReturnPermission129 => {
            let handle = if case == IdentifierSizeCase::ReturnHandle129 {
                format!("{handle}r")
            } else {
                handle
            };
            let count = f.script.log.mark();
            let response = if case == IdentifierSizeCase::ReturnHandle129 {
                Reply::json(answer(V1, deadline()))
            } else {
                Reply::status(StatusCode::NOT_FOUND)
            };
            f.script.extend([response]);
            f.company
                .browser
                .returned(
                    f.company.browser.return_url(&handle, &id)?,
                    true,
                    Outcome::Ignored,
                )
                .await?;
            f.company.attempt(AttemptState::Open).await?;
            f.script.log.quiet_since(count)
        }
        IdentifierSizeCase::AskHandle128
        | IdentifierSizeCase::AskExtraId128
        | IdentifierSizeCase::AskExtraId129 => Ok(()),
        IdentifierSizeCase::AskHandle129 => f.company.attempt(AttemptState::None).await,
    }
}

pub async fn deadline_401(args: &Args) -> Result<()> {
    let mut f = Fixture::start(args, [], []).await?;
    let due = now() + TimeDelta::milliseconds(600);
    f.script
        .asks([Reply::json(json!({"request":REQUEST,"decideBy":due}))]);
    let url = f.begin().await?;
    f.script
        .extend([Reply::status(StatusCode::UNAUTHORIZED).delayed(Duration::from_millis(850))]);
    let response = f.company.browser.return_response(url, true).await?;
    let reads = f.reads();
    let first = reads.first().ok_or(Finding::ReadProof)?;
    if reads.len() > 1
        || f.script
            .log
            .records_since(Mark::START)
            .iter()
            .any(|record| record.at > first.at && matches!(record.call, Call::Token))
    {
        return Err(Finding::TrafficAfterDecision.into());
    }
    f.first_reads(1)?;
    check_outcome(&response, CompanyRoute::Return, Outcome::Ignored)?;
    f.company.attempt(AttemptState::None).await?;
    f.company.empty(HeldState::None).await
}
