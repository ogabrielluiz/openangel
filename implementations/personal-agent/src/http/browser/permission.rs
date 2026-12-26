use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
};

use crate::{
    domain::{AnswerText, PermissionId},
    model::LINE_BREAKS,
    screens::{
        self,
        permission::{ALREADY_SENT, NO_LONGER_WAITING, NOT_SAVED, STAYS_OUT, STOPPED, outcome},
    },
    store::{self, Failure, HeldDecision, HeldOutcome, Session, StopOutcome},
};

use super::{
    Browser, BrowserError, Result, html,
    session::{Fields, Form, FormPath, Page, PagePath},
};

pub(super) async fn home(State(browser): State<Browser>, Page(session): Page) -> Result<Response> {
    home_page(&browser, &session, false)
}

pub(super) async fn add_note(State(browser): State<Browser>, form: Form) -> Result<Response> {
    let text = form.fields.one("text").unwrap_or_default().trim();
    if text.is_empty() || text.chars().count() > 500 || text.contains(LINE_BREAKS) {
        return home_page(&browser, &form.session, true);
    }
    browser.store.add_note(&form.change, text.to_owned())?;
    Ok(Redirect::to("/").into_response())
}

fn home_page(browser: &Browser, session: &Session, refused: bool) -> Result<Response> {
    let (permissions, now) = browser.store.permissions(None)?;
    let notes = browser.store.notes()?;
    Ok(html(
        StatusCode::OK,
        screens::permission::home(
            &permissions,
            now,
            browser.zone,
            session.csrf(),
            &notes,
            refused,
            browser.test_actions,
        ),
    ))
}

pub(super) async fn show(
    State(browser): State<Browser>,
    PagePath(session, id): PagePath<PermissionId>,
) -> Result<Response> {
    permission_page(&browser, &session, &id, None).or_else(|failure| match failure {
        Failure::Denied => Ok(missing(session.csrf())),
        error => Err(error.into()),
    })
}

fn permission_page(
    browser: &Browser,
    session: &Session,
    id: &PermissionId,
    notice: Option<&str>,
) -> store::Result<Response> {
    let permission = browser.store.permission_facts(id)?;
    Ok(html(
        StatusCode::OK,
        screens::permission::render(&permission, browser.zone, session.csrf(), notice),
    ))
}

pub(super) async fn stop(
    State(browser): State<Browser>,
    FormPath(
        Form {
            session, change, ..
        },
        id,
    ): FormPath<PermissionId>,
) -> Result<Response> {
    match browser.store.revoke(&change, &id) {
        Ok(StopOutcome::Ended) => {
            Ok(Redirect::to(&format!("/permissions/{}", id.as_str())).into_response())
        }
        Ok(StopOutcome::EndedInRecord) => {
            Ok(html(StatusCode::OK, outcome(STOPPED, session.csrf())))
        }
        Err(Failure::Denied) => Ok(missing(session.csrf())),
        Err(error) => Err(error.into()),
    }
}

fn missing(csrf: &str) -> Response {
    html(StatusCode::NOT_FOUND, screens::missing(csrf))
}

/// The page carries the words, because the store can have lost them since.
fn refusal(fields: &Fields, sets_aside: bool) -> Option<HeldDecision<'_>> {
    Some(HeldDecision::Refuse {
        words: AnswerText::parse(fields.one("words")?.to_owned())?,
        newest_note: fields.one("newest-note")?.parse().ok()?,
        sets_aside,
    })
}

pub(super) async fn held(
    State(browser): State<Browser>,
    FormPath(
        Form {
            session,
            fields,
            change,
        },
        id,
    ): FormPath<PermissionId>,
) -> Result<Response> {
    let decision = match fields.one("held") {
        Some("send") => fields.one("text").map(HeldDecision::Send),
        Some("drop") => refusal(&fields, false),
        Some("aside") => refusal(&fields, true),
        _ => None,
    };
    let decision = decision.ok_or(BrowserError::Refused)?;
    let sending = matches!(decision, HeldDecision::Send(_));
    let alone = |status, line| Ok(html(status, outcome(line, session.csrf())));
    let notice = match browser.store.decide_held(&change, &id, decision) {
        Ok(HeldOutcome::Done) => {
            return Ok(Redirect::to(&format!("/permissions/{}", id.as_str())).into_response());
        }
        Ok(HeldOutcome::NotSent) => NO_LONGER_WAITING,
        Ok(HeldOutcome::StaysOut) => STAYS_OUT,
        Ok(HeldOutcome::AlreadySent) => ALREADY_SENT,
        // Rule 13: the person is told that the text was not sent, whatever the reason was.
        Err(Failure::Denied) if sending => return alone(StatusCode::NOT_FOUND, NO_LONGER_WAITING),
        Err(Failure::Denied) => return Ok(missing(session.csrf())),
        Err(_) if sending => return alone(StatusCode::INTERNAL_SERVER_ERROR, NOT_SAVED),
        Err(error) => return Err(error.into()),
    };
    match permission_page(&browser, &session, &id, Some(notice)) {
        Ok(page) => Ok(page),
        // The store has lost the permission, and the record has the refusal.
        Err(Failure::Denied) => alone(StatusCode::OK, notice),
        Err(error) => Err(error.into()),
    }
}
