use axum::{
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Redirect, Response},
};

use crate::{
    domain::PermissionId,
    model::LINE_BREAKS,
    screens,
    store::{Failure, HeldDecision, Session},
};

use super::{
    Browser, BrowserError, Result, html,
    session::{Form, FormPath, Page, PagePath},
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
    match browser.store.permission_facts(&id) {
        Ok(permission) => Ok(html(
            StatusCode::OK,
            screens::permission::render(&permission, browser.zone, session.csrf()),
        )),
        Err(Failure::Denied) => Ok(missing(session.csrf())),
        Err(error) => Err(error.into()),
    }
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
        Ok(()) => Ok(Redirect::to(&format!("/permissions/{}", id.as_str())).into_response()),
        Err(Failure::Denied) => Ok(missing(session.csrf())),
        Err(error) => Err(error.into()),
    }
}

fn missing(csrf: &str) -> Response {
    html(StatusCode::NOT_FOUND, screens::missing(csrf))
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
    let text = fields.one("text").ok_or(BrowserError::Refused)?;
    let decision = match fields.one("held") {
        Some("send") => HeldDecision::Send,
        Some("drop") => HeldDecision::Drop,
        _ => return Err(BrowserError::Refused),
    };
    match browser.store.decide_held(&change, &id, text, decision) {
        Ok(()) => Ok(Redirect::to(&format!("/permissions/{}", id.as_str())).into_response()),
        Err(Failure::Denied) => Ok(missing(session.csrf())),
        Err(error) => Err(error.into()),
    }
}
