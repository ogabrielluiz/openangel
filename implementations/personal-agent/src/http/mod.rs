mod browser;
mod errors;
mod oauth;
mod owner;
mod permissions;

use axum::{
    Router,
    body::{Body, Bytes, to_bytes},
    extract::{FromRequest, Request},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::Response,
};
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::{Origin, ScreenZone, domain::AccessToken, drafting::Drafting, store::Store};
use errors::ProblemError;
use owner::Owner;

pub(crate) fn router(
    store: &Store,
    origin: &Origin,
    drafting: Drafting,
    zone: ScreenZone,
    test_actions: bool,
    registration: bool,
) -> Router {
    let owner = Owner::new(store.clone(), origin);
    oauth::router(store.tokens())
        .merge(permissions::router(store.company()))
        .merge(owner::router(owner, test_actions))
        .merge(browser::router(
            store.clone(),
            origin,
            drafting,
            zone,
            test_actions,
            registration,
        ))
        .fallback(|| async { ProblemError::generic(StatusCode::NOT_FOUND, "Endpoint not found.") })
        .method_not_allowed_fallback(|| async {
            ProblemError::generic(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed.")
        })
        .layer(middleware::from_fn_with_state(
            store.clone(),
            owner::authorize,
        ))
        .layer(middleware::from_fn(privacy_headers))
}

async fn privacy_headers(request: Request, next: Next) -> Response {
    let is_consent_path = request.uri().path().starts_with(browser::CONNECT)
        || request.uri().path().starts_with(browser::REGISTER);
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if is_consent_path {
        headers.insert(
            header::REFERRER_POLICY,
            HeaderValue::from_static("no-referrer"),
        );
    }
    response
}

async fn limit_request_body(
    request: Request,
    next: Next,
    limit: usize,
) -> Result<Response, ProblemError> {
    let (parts, body) = request.into_parts();
    let bytes = to_bytes(body, limit).await.map_err(|error| {
        let status = match std::error::Error::source(&error) {
            Some(source) if source.is::<http_body_util::LengthLimitError>() => {
                StatusCode::PAYLOAD_TOO_LARGE
            }
            _ => StatusCode::BAD_REQUEST,
        };
        ProblemError::generic(status, "Could not read the request body.")
    })?;
    Ok(next
        .run(Request::from_parts(parts, Body::from(bytes)))
        .await)
}

fn content_type(headers: &HeaderMap) -> Option<mime::Mime> {
    headers
        .get(header::CONTENT_TYPE)?
        .to_str()
        .ok()?
        .parse()
        .ok()
}

enum BodyError {
    MediaType,
    Unreadable,
}

async fn read_body(request: Request, accepts: fn(&mime::Mime) -> bool) -> Result<Bytes, BodyError> {
    if !content_type(request.headers())
        .as_ref()
        .is_some_and(accepts)
    {
        return Err(BodyError::MediaType);
    }
    Bytes::from_request(request, &())
        .await
        .map_err(|_| BodyError::Unreadable)
}

fn credential<'a>(headers: &'a HeaderMap, scheme: &str) -> Option<&'a str> {
    let mut values = headers.get_all(header::AUTHORIZATION).iter();
    let (kind, credentials) = values.next()?.to_str().ok()?.split_once(' ')?;
    let credentials = credentials.trim_start_matches(' ');
    (values.next().is_none()
        && kind.eq_ignore_ascii_case(scheme)
        && !credentials.is_empty()
        && !credentials.bytes().any(|c| c.is_ascii_whitespace()))
    .then_some(credentials)
}

fn bearer(headers: &HeaderMap) -> Result<AccessToken, ProblemError> {
    credential(headers, "Bearer")
        .map(|raw| AccessToken(raw.to_owned()))
        .ok_or_else(ProblemError::missing_token)
}

use crate::json_object;

async fn body<T: DeserializeOwned>(request: Request) -> Result<T, ProblemError> {
    let invalid_json = || {
        ProblemError::generic(
            StatusCode::BAD_REQUEST,
            "Expected a valid JSON request body.",
        )
    };
    let bytes = read_body(request, |kind| {
        kind.type_() == "application"
            && (kind.subtype() == "json" || kind.suffix().is_some_and(|suffix| suffix == "json"))
    })
    .await
    .map_err(|_| invalid_json())?;
    if let Some(value) = json_object(&bytes) {
        return Ok(value);
    }
    serde_json::from_slice::<Value>(&bytes).map_err(|_| invalid_json())?;
    Err(ProblemError::invalid(
        "The request body has invalid or missing members.",
    ))
}
