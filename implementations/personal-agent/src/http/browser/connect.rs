use std::{collections::BTreeSet, fmt::Display, str::FromStr};

use axum::{
    extract::{RawQuery, State},
    http::{HeaderValue, StatusCode, header},
    response::Response,
};
use url::Url;

use crate::{
    domain::{Approved, Decision, NoteIds, RequestId, Return, Sharing},
    drafting::{PreviewPage, PreviewState},
    screens::{self, share::Selection},
    store::{Failure, Redraft, Session, ShareOutcome},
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

pub(super) async fn get(
    State(browser): State<Browser>,
    PagePath(session, id): PagePath<RequestId>,
    RawQuery(query): RawQuery,
) -> Result<Response> {
    let query = query.as_deref();
    let changed = query == Some(screens::share::CHANGED);
    let reply = Reply {
        browser: &browser,
        session: &session,
        id: &id,
        by_itself: changed || query == Some(screens::share::AGAIN),
    };
    let preview = browser.drafting.open(&id).await;
    reply.page(preview, None, changed)
}

/// What the person had chosen, and on which preview.
struct Posted<'a> {
    preview: &'a str,
    selection: Selection,
}

/// Who gets the reply, and about which request.
struct Reply<'a> {
    browser: &'a Browser,
    session: &'a Session,
    id: &'a RequestId,
    /// The page opened itself again while the agent writes. No press led to it.
    by_itself: bool,
}

impl Reply<'_> {
    /// `changed` means that the page of the person was out of date, so what they pressed did not count.
    fn page(
        &self,
        result: crate::store::Result<PreviewPage>,
        posted: Option<Posted<'_>>,
        mut changed: bool,
    ) -> Result<Response> {
        let preview = match result {
            Ok(value) => value,
            Err(failure) => return self.failed(failure),
        };
        let selection = posted.and_then(|posted| {
            let current =
                matches!(&preview.state, PreviewState::Ready(ready) if ready.id == posted.preview);
            changed |= !current;
            current.then_some(posted.selection)
        });
        let data = screens::share::SharePage::new(preview, selection, changed, self.by_itself)
            .ok_or(BrowserError::Refused)?;
        let page = screens::share::render(&data, self.browser.zone, self.session.csrf());
        let mut response = html(StatusCode::OK, page.body);
        if let Some(refresh) = page.refresh {
            let refresh = HeaderValue::try_from(refresh).expect("the page can set this header");
            response.headers_mut().insert(header::REFRESH, refresh);
        }
        Ok(response)
    }

    fn failed(&self, failure: Failure) -> Result<Response> {
        let csrf = self.session.csrf();
        match failure {
            // Rule 2: the person can have said yes here before, and not have seen the reply.
            Failure::RequestUnavailable => {
                let issuer = &self.browser.issuer;
                Ok(match self.browser.store.unread(self.session, self.id)? {
                    Some(unread) => html(
                        StatusCode::OK,
                        screens::share::unread(&unread, issuer, csrf),
                    ),
                    None => html(StatusCode::NOT_FOUND, screens::nothing(csrf)),
                })
            }
            Failure::Denied => Err(BrowserError::Refused),
            error => Err(error.into()),
        }
    }

    fn decided(&self, back: &Return) -> Response {
        go_back(
            back.company.as_str(),
            &back.url(&self.browser.issuer),
            self.session,
        )
    }
}

pub(super) async fn post(
    State(browser): State<Browser>,
    FormPath(form, id): FormPath<RequestId>,
) -> Result<Response> {
    let reply = Reply {
        browser: &browser,
        session: &form.session,
        id: &id,
        by_itself: false,
    };
    let fields = &form.fields;
    let decision = fields.one("decision");
    if decision == Some("none") {
        let decided = browser
            .store
            .decide(&form.change, &id, Decision::DoNotShare);
        return decided.map_or_else(
            |failure| reply.failed(failure),
            |back| Ok(reply.decided(&back)),
        );
    }
    let shown = fields.one("preview");
    let keep = chosen::<usize>(fields, "keep")?;
    let mode = mode(fields);
    let put_back = fields.one("put-back").filter(|_| decision.is_none());
    if put_back.is_some() || decision == Some("redraft") {
        let leave_out: NoteIds = chosen(fields, "exclude")?;
        let mode = mode.ok_or(BrowserError::Refused)?;
        let redraft = Redraft {
            put_back,
            leave_out: &leave_out,
        };
        let counted = browser
            .store
            .redraft(&form.change, &id, shown, &keep, mode, redraft);
        return match counted {
            Ok(counted) => {
                let preview = browser.drafting.open(&id).await;
                reply.page(preview, None, !counted)
            }
            Err(failure) => reply.failed(failure),
        };
    }
    match decision {
        Some("share") => {
            if fields.values("exclude").next().is_some() {
                return Err(BrowserError::Refused);
            }
            let preview = shown.ok_or(BrowserError::Refused)?;
            let mode = mode.ok_or(BrowserError::Refused)?;
            let approved = Approved {
                preview,
                replaces: fields.one("replaces"),
                kept: &keep,
                mode,
            };
            let outcome =
                browser
                    .store
                    .approve_preview(&form.change, &form.session, &id, &approved);
            let changed = match outcome {
                Ok(ShareOutcome::Shared(back)) => return Ok(reply.decided(&back)),
                Ok(ShareOutcome::NothingKept) => false,
                Ok(ShareOutcome::Changed) => true,
                Err(failure) => return reply.failed(failure),
            };
            let mode = Some(mode);
            let posted = Posted {
                preview,
                selection: Selection { keep, mode },
            };
            let preview = browser.drafting.open(&id).await;
            reply.page(preview, Some(posted), changed)
        }
        Some("again") if keep.is_empty() => {
            let preview = browser.drafting.retry(&id).await;
            reply.page(preview, None, false)
        }
        Some("again") => Err(BrowserError::Refused),
        _ => {
            if shown.is_none() && !keep.is_empty() {
                return Err(BrowserError::Refused);
            }
            let posted = shown.map(|preview| Posted {
                preview,
                selection: Selection { keep, mode },
            });
            let preview = browser.drafting.open(&id).await;
            reply.page(preview, posted, false)
        }
    }
}

pub(super) fn go_back(company: &str, address: &Url, session: &Session) -> Response {
    let mut response = html(
        StatusCode::OK,
        screens::back(company, address.as_str(), session.csrf()),
    );
    let refresh =
        HeaderValue::from_str(&format!("0; url={address}")).expect("URL can be used in a header");
    response.headers_mut().insert(header::REFRESH, refresh);
    response
}
