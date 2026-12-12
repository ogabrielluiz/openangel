use axum::{
    extract::{FromRequest, FromRequestParts, Path, Request},
    http::{HeaderMap, HeaderValue, header, request::Parts},
    response::{Redirect, Response},
};

use crate::{
    domain::{PermissionId, RegistrationId, RequestId},
    http::read_body,
    screens,
    store::{Change, SESSION_LIFETIME, Session},
};

use super::{Browser, BrowserError, Result};

const COOKIE: &str = "oa_session";

fn session(browser: &Browser, headers: &HeaderMap) -> Result<Option<Session>> {
    let mut values = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .filter_map(|(name, value)| (name == COOKIE).then_some(value));
    match (values.next(), values.next()) {
        (Some(id), None) => Ok(browser.store.session(id)?),
        _ => Ok(None),
    }
}

pub(super) fn set_cookie(response: &mut Response, browser: &Browser, session: Option<&Session>) {
    let (id, age) = session.map_or(("", 0), |s| (s.id(), SESSION_LIFETIME.num_seconds()));
    let secure = if browser.secure { "; Secure" } else { "" };
    let cookie = format!("{COOKIE}={id}; HttpOnly; SameSite=Lax; Path=/; Max-Age={age}{secure}");
    response.headers_mut().insert(
        header::SET_COOKIE,
        HeaderValue::from_str(&cookie).expect("valid session cookie"),
    );
}

pub(super) struct Fields(Vec<(String, String)>);

impl Fields {
    pub(super) fn parse(query: &str) -> Option<Self> {
        serde_urlencoded::from_str(query).ok().map(Self)
    }

    pub(super) fn one(&self, field: &'static str) -> Option<&str> {
        let mut values = self.values(field);
        let value = values.next()?;
        values.next().is_none().then_some(value)
    }

    pub(super) fn values<'a>(&'a self, field: &'static str) -> impl Iterator<Item = &'a str> {
        self.0
            .iter()
            .filter_map(move |(key, value)| (key == field).then_some(value.as_str()))
    }
}

pub(super) async fn fields(request: Request) -> Result<Fields> {
    if request
        .headers()
        .get_all("sec-fetch-site")
        .iter()
        .any(|value| value != "same-origin")
    {
        return Err(BrowserError::Refused);
    }
    let bytes = read_body(request, |kind| {
        kind.essence_str() == "application/x-www-form-urlencoded"
    })
    .await
    .map_err(|_| BrowserError::Refused)?;
    serde_urlencoded::from_bytes(&bytes)
        .map(Fields)
        .map_err(|_| BrowserError::Refused)
}

pub(super) struct Page(pub(super) Session);

impl FromRequestParts<Browser> for Page {
    type Rejection = BrowserError;

    async fn from_request_parts(parts: &mut Parts, browser: &Browser) -> Result<Self> {
        if let Some(session) = session(browser, &parts.headers)? {
            return Ok(Self(session));
        }
        let query =
            serde_urlencoded::to_string([("next", parts.uri.path())]).expect("path serializes");
        Err(BrowserError::Redirect(Redirect::to(&format!(
            "/sign-in?{query}"
        ))))
    }
}

pub(super) struct Form {
    pub(super) session: Session,
    pub(super) change: Change,
    pub(super) fields: Fields,
}

impl FromRequest<Browser> for Form {
    type Rejection = BrowserError;

    async fn from_request(request: Request, browser: &Browser) -> Result<Self> {
        let session = session(browser, request.headers())?.ok_or(BrowserError::Refused)?;
        let fields = fields(request).await?;
        let change = fields
            .one("csrf")
            .and_then(|value| session.confirm(value))
            .ok_or(BrowserError::Refused)?;
        Ok(Self {
            session,
            change,
            fields,
        })
    }
}

pub(super) trait BrowserId: Sized {
    fn parse(raw: String) -> Option<Self>;
    fn missing(csrf: &str) -> screens::Markup;
}

impl BrowserId for RequestId {
    fn parse(raw: String) -> Option<Self> {
        Self::parse(raw)
    }
    fn missing(csrf: &str) -> screens::Markup {
        screens::nothing(csrf)
    }
}

impl BrowserId for RegistrationId {
    fn parse(raw: String) -> Option<Self> {
        Self::parse(raw)
    }

    fn missing(csrf: &str) -> screens::Markup {
        screens::nothing(csrf)
    }
}

impl BrowserId for PermissionId {
    fn parse(raw: String) -> Option<Self> {
        Self::parse(raw)
    }
    fn missing(csrf: &str) -> screens::Markup {
        screens::missing(csrf)
    }
}

async fn path_id<T: BrowserId>(
    parts: &mut Parts,
    browser: &Browser,
    session: &Session,
) -> Result<T> {
    // Preserve the literal identifier spelling used by browser requests.
    if !parts.uri.path().contains('%')
        && let Ok(Path(raw)) = Path::<String>::from_request_parts(parts, browser).await
        && let Some(id) = T::parse(raw)
    {
        return Ok(id);
    }
    Err(BrowserError::Missing(T::missing(session.csrf())))
}

pub(super) struct PagePath<T>(pub(super) Session, pub(super) T);

impl<T: BrowserId> FromRequestParts<Browser> for PagePath<T> {
    type Rejection = BrowserError;

    async fn from_request_parts(parts: &mut Parts, browser: &Browser) -> Result<Self> {
        let Page(session) = Page::from_request_parts(parts, browser).await?;
        let id = path_id(parts, browser, &session).await?;
        Ok(Self(session, id))
    }
}

pub(super) struct FormPath<T>(pub(super) Form, pub(super) T);

impl<T: BrowserId> FromRequest<Browser> for FormPath<T> {
    type Rejection = BrowserError;

    async fn from_request(request: Request, browser: &Browser) -> Result<Self> {
        let (mut parts, body) = request.into_parts();
        let form = Form::from_request(Request::from_parts(parts.clone(), body), browser).await?;
        let id = path_id(&mut parts, browser, &form.session).await?;
        Ok(Self(form, id))
    }
}
