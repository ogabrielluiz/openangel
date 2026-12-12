use axum::{
    Extension, Json, Router,
    extract::{Path, Request, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::SecondsFormat;
use serde::Deserialize;
use serde_json::{Value, json};
use url::Url;

use crate::{
    domain::{Line, RegistrationId, ReturnAddress},
    http::{ProblemError, body, limit_request_body},
    screens,
    store::{Failure, Session},
    wire::owner::RegistrationView,
};

use super::{
    Browser, BrowserError, CONNECT, REGISTER, connect, html,
    session::{FormPath, PagePath},
};

const REGISTRATIONS: &str = "/openangel/registrations";

pub(super) fn router(enabled: bool) -> Router<Browser> {
    let routes = Router::new().route(
        "/openangel/discovery",
        get(metadata).layer(Extension(enabled)),
    );
    if !enabled {
        return routes;
    }
    let backend = Router::new()
        .route(REGISTRATIONS, post(begin))
        .route("/openangel/registrations/{id}/exchange", post(exchange))
        .route_layer(middleware::from_fn(backend_only));
    routes
        .merge(backend)
        .route("/openangel/register/{id}", get(prompt).post(decide))
}

async fn metadata(
    State(browser): State<Browser>,
    Extension(enabled): Extension<bool>,
) -> Json<Value> {
    let issuer = browser.issuer.as_ref();
    Json(json!({
        "issuer": issuer,
        "version": "0.2",
        "tokenEndpoint": format!("{issuer}/openangel/token"),
        "permissionsEndpoint": format!("{issuer}/openangel/permissions"),
        "connectEndpoint": format!("{issuer}{CONNECT}"),
        "registration": enabled.then(|| json!({
            "profile": "owner-approval-v1",
            "endpoint": format!("{issuer}{REGISTRATIONS}"),
            "approvalEndpoint": format!("{issuer}{REGISTER}"),
            "challengeMethod": "S256",
        })),
    }))
}

async fn backend_only(request: Request, next: Next) -> Result<Response, ProblemError> {
    if request.headers().contains_key(header::ORIGIN)
        || request.headers().contains_key("sec-fetch-site")
    {
        return Err(ProblemError::generic(
            StatusCode::FORBIDDEN,
            "Use the app's server for registration.",
        ));
    }
    if request.uri().query().is_some() || request.uri().path().contains('%') {
        return Err(ProblemError::generic(
            StatusCode::BAD_REQUEST,
            "Unexpected registration address.",
        ));
    }
    limit_request_body(request, next, 4096).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Initiation {
    return_address: String,
    code_challenge: String,
}

fn app(browser: &Browser, raw: &str) -> Option<(Line, ReturnAddress)> {
    let url = Url::parse(raw).ok()?;
    let origin = url.origin().ascii_serialization();
    if raw.len() > 1024
        || raw != url.as_str()
        || origin == *browser.issuer
        || (browser.secure && url.scheme() != "https")
        || url.path() == "/"
        || url.path().contains("//")
        || !url
            .path()
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._~/".contains(&b))
    {
        return None;
    }
    Some((Line::parse(origin)?, ReturnAddress::parse(raw)?))
}

async fn begin(State(browser): State<Browser>, request: Request) -> Result<Response, ProblemError> {
    let initiation: Initiation = body(request).await?;
    let (name, address) = app(&browser, &initiation.return_address)
        .ok_or_else(|| ProblemError::invalid("Expected a canonical app return address."))?;
    let challenge = URL_SAFE_NO_PAD
        .decode(initiation.code_challenge)
        .ok()
        .and_then(|bytes| bytes.try_into().ok())
        .ok_or_else(|| ProblemError::invalid("Expected an S256 code challenge."))?;
    let (id, until) = browser
        .registrations
        .begin(name, address, challenge)
        .map_err(|failure| match failure {
            Failure::TooManyOpenRequests => ProblemError::generic(
                StatusCode::TOO_MANY_REQUESTS,
                "Too many pending registrations.",
            ),
            other => other.into(),
        })?;
    Ok((StatusCode::CREATED, Json(json!({
        "registration": id.as_str(), "decideBy": until.to_rfc3339_opts(SecondsFormat::Millis, true)
    }))).into_response())
}

fn page_error(failure: Failure, session: &Session) -> BrowserError {
    match failure {
        Failure::RequestUnavailable => BrowserError::Missing(screens::nothing(session.csrf())),
        other => other.into(),
    }
}

async fn prompt(
    State(browser): State<Browser>,
    PagePath(session, id): PagePath<RegistrationId>,
) -> super::Result<Response> {
    let (name, address) = browser
        .registrations
        .prompt(&id)
        .map_err(|error| page_error(error, &session))?;
    Ok(html(
        StatusCode::OK,
        screens::registration(&name, &address, id.as_str(), session.csrf()),
    ))
}

async fn decide(
    State(browser): State<Browser>,
    FormPath(form, id): FormPath<RegistrationId>,
) -> super::Result<Response> {
    if form.fields.one("registration") != Some(id.as_str()) {
        return Err(BrowserError::Refused);
    }
    let approve = match form.fields.one("decision") {
        Some("register") => true,
        Some("decline") => false,
        _ => return Err(BrowserError::Refused),
    };
    let (name, address, code) = browser
        .registrations
        .decide(&id, form.change, approve)
        .map_err(|error| page_error(error, &form.session))?;
    let mut destination = Url::parse(&address).map_err(|_| BrowserError::Internal)?;
    destination
        .query_pairs_mut()
        .append_pair("registration", id.as_str())
        .append_pair("iss", &browser.issuer);
    if let Some(code) = code {
        destination.query_pairs_mut().append_pair("code", &code);
    }
    connect::completed(Ok(destination), &name, &form.session)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Exchange {
    return_address: String,
    code: String,
    code_verifier: String,
}

async fn exchange(
    State(browser): State<Browser>,
    Path(raw): Path<String>,
    request: Request,
) -> Result<Response, ProblemError> {
    let id = RegistrationId::parse(raw).ok_or_else(ProblemError::request_unavailable)?;
    let proof: Exchange = body(request).await?;
    if proof.code_verifier.len() != 43
        || !proof
            .code_verifier
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return Err(ProblemError::request_unavailable());
    }
    let (client_id, client_secret) = browser.registrations.exchange(
        id,
        &proof.code,
        &proof.code_verifier,
        &proof.return_address,
    )?;
    Ok((
        StatusCode::CREATED,
        Json(RegistrationView {
            client_id: client_id.as_str(),
            client_secret,
        }),
    )
        .into_response())
}
