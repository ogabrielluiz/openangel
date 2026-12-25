use std::{collections::BTreeSet, fmt::Display, str::FromStr};

use axum::{
    extract::State,
    http::{HeaderValue, StatusCode, header},
    response::Response,
};
use url::Url;

use crate::{
    domain::{Decision, NoteIds, RequestId, Sharing},
    drafting::{PreviewPage, PreviewState},
    screens::{self, share::Selection},
    store::{Failure, Session},
};

use super::{
    Browser, BrowserError, Result, html,
    session::{Fields, FormPath, PagePath},
};

fn chosen<T: Display + FromStr + Ord>(fields: &Fields, name: &'static str) -> Result<BTreeSet<T>> {
    let mut values = BTreeSet::new();
    for raw in fields.values(name) {
        let value: T = raw.parse().map_err(|_| BrowserError::Refused)?;
        if raw != value.to_string() || !values.insert(value) {
            return Err(BrowserError::Refused);
        }
    }
    Ok(values)
}

fn mode(fields: &Fields) -> Option<Sharing> {
    match fields.one("mode") {
        Some("once") => Some(Sharing::ShareOnce),
        Some("current") if sends_unseen(fields) => Some(Sharing::KeepCurrentUnseen),
        Some("current") => Some(Sharing::KeepCurrent),
        _ => None,
    }
}

// The cleared box leaves only the hidden "no". Any other form keeps the safe choice.
fn sends_unseen(fields: &Fields) -> bool {
    fields.values("see-first").eq(["no"])
}

fn nothing(session: &Session) -> Response {
    html(StatusCode::NOT_FOUND, screens::nothing(session.csrf()))
}

pub(super) async fn get(
    State(browser): State<Browser>,
    PagePath(session, id): PagePath<RequestId>,
) -> Result<Response> {
    sharing_page(browser.drafting.open(&id).await, None, &session)
}

fn sharing_page(
    result: crate::store::Result<PreviewPage>,
    selection: Option<(&str, Selection)>,
    session: &Session,
) -> Result<Response> {
    let preview = match result {
        Ok(value) => value,
        Err(Failure::RequestUnavailable) => return Ok(nothing(session)),
        Err(error) => return Err(error.into()),
    };
    let selection = if let Some((shown, selection)) = selection {
        if !matches!(&preview.state, PreviewState::Ready(ready) if ready.id == shown) {
            return Err(BrowserError::Refused);
        }
        Some(selection)
    } else {
        None
    };
    let data = screens::share::SharePage::new(preview, selection).ok_or(BrowserError::Refused)?;
    let page = screens::share::render(&data, session.csrf());
    let mut response = html(StatusCode::OK, page.body);
    if let Some(refresh) = page.refresh {
        response
            .headers_mut()
            .insert(header::REFRESH, HeaderValue::from_static(refresh));
    }
    Ok(response)
}

pub(super) async fn post(
    State(browser): State<Browser>,
    FormPath(form, id): FormPath<RequestId>,
) -> Result<Response> {
    let session = &form.session;
    let request = match browser.store.request(&id) {
        Ok(request) => request,
        Err(Failure::RequestUnavailable) => return Ok(nothing(session)),
        Err(error) => return Err(error.into()),
    };
    let company = request.company.name.as_str();
    let fields = &form.fields;
    let decision = fields.one("decision");
    if decision == Some("none") {
        return completed(
            browser
                .store
                .decide(&form.change, &id, Decision::DoNotShare),
            company,
            session,
        );
    }
    let shown = fields.one("preview");
    let keep = chosen::<usize>(fields, "keep")?;
    let mode = mode(fields);
    match decision {
        Some("redraft") => {
            let shown = shown.ok_or(BrowserError::Refused)?;
            let excluded: NoteIds = chosen(fields, "exclude")?;
            let mode = mode.ok_or(BrowserError::Refused)?;
            match browser
                .store
                .redraft(&form.change, &id, shown, &excluded, &keep, mode)
            {
                Ok(()) => sharing_page(browser.drafting.open(&id).await, None, session),
                Err(Failure::RequestUnavailable) => Ok(nothing(session)),
                Err(Failure::Denied) => Err(BrowserError::Refused),
                Err(error) => Err(error.into()),
            }
        }
        Some("share") => {
            if fields.values("exclude").next().is_some() {
                return Err(BrowserError::Refused);
            }
            let shown = shown.ok_or(BrowserError::Refused)?;
            let mode = mode.ok_or(BrowserError::Refused)?;
            match browser
                .store
                .approve_preview(&form.change, &id, shown, &keep, mode)
            {
                Ok(None) => sharing_page(
                    browser.drafting.open(&id).await,
                    Some((
                        shown,
                        Selection {
                            keep,
                            mode: Some(mode),
                        },
                    )),
                    session,
                ),
                Ok(Some(address)) => completed(Ok(address), company, session),
                Err(error) => completed(Err(error), company, session),
            }
        }
        Some("again") if keep.is_empty() => {
            sharing_page(browser.drafting.retry(&id).await, None, session)
        }
        Some("again") => Err(BrowserError::Refused),
        _ => {
            if shown.is_none() && !keep.is_empty() {
                return Err(BrowserError::Refused);
            }
            let selection = shown.map(|shown| (shown, Selection { keep, mode }));
            sharing_page(browser.drafting.open(&id).await, selection, session)
        }
    }
}

pub(super) fn completed(
    result: crate::store::Result<Url>,
    company: &str,
    session: &Session,
) -> Result<Response> {
    match result {
        Ok(address) => {
            let mut response = html(
                StatusCode::OK,
                screens::back(company, address.as_str(), session.csrf()),
            );
            let refresh = HeaderValue::from_str(&format!("0; url={address}"))
                .expect("URL can be used in a header");
            response.headers_mut().insert(header::REFRESH, refresh);
            Ok(response)
        }
        Err(Failure::RequestUnavailable) => Ok(nothing(session)),
        Err(Failure::Denied) => Err(BrowserError::Refused),
        Err(error) => Err(error.into()),
    }
}
