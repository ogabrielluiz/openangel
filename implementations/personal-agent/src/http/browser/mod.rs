mod connect;
mod permission;
mod registration;
mod session;

use std::sync::Arc;

use axum::{
    Router,
    extract::{RawQuery, Request, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use url::{Position, Url};

use crate::{
    domain::{RegistrationId, RequestId},
    drafting::Drafting,
    screens::{self, ScreenZone},
    store::{Failure, Registrations, Store},
};

use session::{Fields, Form, set_cookie};

const STYLE: &str = include_str!("../../screens/screen.css");
const CSP: &str = "default-src 'none'; style-src 'self'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'";

pub(super) const REGISTER: &str = "/openangel/register/";
pub(super) const CONNECT: &str = "/openangel/connect/";

type Result<T> = std::result::Result<T, BrowserError>;

enum BrowserError {
    Refused,
    Missing(screens::Markup),
    Redirect(Redirect),
    Internal,
}

impl From<Failure> for BrowserError {
    fn from(_: Failure) -> Self {
        Self::Internal
    }
}

impl IntoResponse for BrowserError {
    fn into_response(self) -> Response {
        match self {
            Self::Missing(page) => html(StatusCode::NOT_FOUND, page),
            Self::Refused => html(StatusCode::FORBIDDEN, screens::refused()),
            Self::Redirect(redirect) => redirect.into_response(),
            Self::Internal => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "The page could not be loaded.",
            )
                .into_response(),
        }
    }
}

#[derive(Clone)]
struct Browser {
    store: Store,
    drafting: Drafting,
    host: Arc<str>,
    default_port: Option<u16>,
    secure: bool,
    zone: ScreenZone,
    test_actions: bool,
    registrations: Registrations,
    issuer: Arc<str>,
}

pub(super) fn router(
    store: Store,
    origin: &Url,
    drafting: Drafting,
    zone: ScreenZone,
    test_actions: bool,
    registration: bool,
) -> Router {
    let browser = Browser {
        registrations: Registrations::new(store.clone()),
        issuer: Arc::from(origin.origin().ascii_serialization()),
        store,
        drafting,
        zone,
        test_actions,
        host: Arc::from(&origin[Position::BeforeHost..Position::AfterPort]),
        secure: origin.scheme() == "https",
        default_port: origin
            .port()
            .is_none()
            .then(|| origin.port_or_known_default())
            .flatten(),
    };
    Router::new()
        .merge(registration::router(registration))
        .route("/", get(permission::home))
        .route("/notes", post(permission::add_note))
        .route("/permissions/{id}", get(permission::show))
        .route("/permissions/{id}/stop", post(permission::stop))
        .route("/permissions/{id}/held", post(permission::held))
        .route("/screen.css", get(stylesheet))
        .route("/sign-in", get(sign_in).post(start_session))
        .route("/sign-out", post(end_session))
        .route(
            "/openangel/connect/{id}",
            get(connect::get).post(connect::post),
        )
        .route_layer(middleware::from_fn_with_state(browser.clone(), own_host))
        .with_state(browser)
}

async fn own_host(State(browser): State<Browser>, request: Request, next: Next) -> Response {
    let mut hosts = request.headers().get_all(header::HOST).iter();
    let host = hosts.next().and_then(|value| value.to_str().ok());
    if !host.is_some_and(|host| matches_host(&browser, host)) || hosts.next().is_some() {
        return (
            StatusCode::FORBIDDEN,
            "This host does not serve these pages.",
        )
            .into_response();
    }
    next.run(request).await
}

fn matches_host(browser: &Browser, host: &str) -> bool {
    host.eq_ignore_ascii_case(&browser.host)
        || browser.default_port.is_some_and(|port| {
            host.rsplit_once(':').is_some_and(|(name, number)| {
                name.eq_ignore_ascii_case(&browser.host) && number == port.to_string()
            })
        })
}

async fn stylesheet() -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE.as_str(), "text/css"),
            ("cross-origin-resource-policy", "same-origin"),
        ],
        STYLE,
    )
}

fn html(status: StatusCode, body: screens::Markup) -> Response {
    (
        status,
        [
            ("content-security-policy", CSP),
            ("x-frame-options", "DENY"),
            ("referrer-policy", "no-referrer"),
            ("x-content-type-options", "nosniff"),
            ("cross-origin-opener-policy", "same-origin"),
            ("cross-origin-resource-policy", "same-origin"),
        ],
        Html(body.into_string()),
    )
        .into_response()
}

fn next_path(raw: Option<&str>) -> &str {
    raw.filter(|path| {
        path.strip_prefix(CONNECT)
            .and_then(|id| RequestId::parse(id.to_owned()))
            .is_some()
            || path
                .strip_prefix(REGISTER)
                .and_then(|id| RegistrationId::parse(id.to_owned()))
                .is_some()
    })
    .unwrap_or("/")
}

async fn sign_in(RawQuery(query): RawQuery) -> Response {
    let fields = query.as_deref().and_then(Fields::parse);
    let next = next_path(fields.as_ref().and_then(|fields| fields.one("next")));
    html(StatusCode::OK, screens::sign_in(next, false))
}

async fn start_session(State(browser): State<Browser>, request: Request) -> Result<Response> {
    let fields = session::fields(request).await?;
    let next = next_path(fields.one("next"));
    let code = fields.one("code").unwrap_or_default();
    let Some(session) = browser.store.sign_in(code)? else {
        return Ok(html(StatusCode::OK, screens::sign_in(next, true)));
    };
    let mut response = Redirect::to(next).into_response();
    set_cookie(&mut response, &browser, Some(&session));
    Ok(response)
}

async fn end_session(State(browser): State<Browser>, form: Form) -> Result<Response> {
    browser.store.sign_out(&form.change, &form.session)?;
    let mut response = Redirect::to("/sign-in").into_response();
    set_cookie(&mut response, &browser, None);
    Ok(response)
}
