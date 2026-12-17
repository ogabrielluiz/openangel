use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State, rejection::BytesRejection},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
    routing::post,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::Deserialize;

use super::{content_type, credential};
use crate::{
    domain::ClientId,
    store::{TokenFailure, TokenStore},
    wire::{TokenProblem, TokenResponse},
};

pub(super) fn router(tokens: TokenStore) -> Router {
    Router::new()
        .route("/openangel/token", post(token))
        .layer(DefaultBodyLimit::max(16 * 1024))
        .with_state(tokens)
}

#[derive(Deserialize)]
struct TokenForm {
    grant_type: String,
    #[cfg(feature = "request-retry")]
    openangel_request_profiles: Option<String>,
}

async fn token(
    State(tokens): State<TokenStore>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, TokenFailure> {
    let (client, secret) = basic(&headers).ok_or(TokenFailure::InvalidClient)?;
    tokens.authenticate_client(&client, &secret)?;
    if !is_form(&headers) {
        return Err(TokenFailure::InvalidRequest);
    }
    let body = body.map_err(|_| TokenFailure::InvalidRequest)?;
    let form: TokenForm =
        serde_urlencoded::from_bytes(&body).map_err(|_| TokenFailure::InvalidRequest)?;
    if form.grant_type.is_empty() {
        return Err(TokenFailure::InvalidRequest);
    }
    if form.grant_type != "client_credentials" {
        return Err(TokenFailure::UnsupportedFlow);
    }
    let (token, expires_in) = tokens.mint(&client)?;
    let reply = TokenResponse::new(&token, expires_in);
    #[cfg(feature = "request-retry")]
    let reply = if form.openangel_request_profiles.as_deref() == Some("1") {
        reply.with_request_profiles(tokens.retry_prefix())
    } else {
        reply
    };
    Ok(([(header::PRAGMA, "no-cache")], Json(reply)).into_response())
}

fn is_form(headers: &HeaderMap) -> bool {
    headers.get_all(header::CONTENT_TYPE).iter().count() == 1
        && content_type(headers).is_some_and(|value| {
            value.essence_str() == mime::APPLICATION_WWW_FORM_URLENCODED.as_ref()
        })
}

fn basic(headers: &HeaderMap) -> Option<(ClientId, String)> {
    let decoded = String::from_utf8(STANDARD.decode(credential(headers, "Basic")?).ok()?).ok()?;
    let (id, secret) = decoded.split_once(':')?;
    Some((
        ClientId::parse(decode_component(id)?)?,
        decode_component(secret)?,
    ))
}

fn decode_component(raw: &str) -> Option<String> {
    let mut bytes = raw.bytes();
    let mut decoded = Vec::with_capacity(raw.len());
    while let Some(byte) = bytes.next() {
        let byte = match byte {
            b'+' => b' ',
            b'%' => {
                let high = (bytes.next()? as char).to_digit(16)?;
                let low = (bytes.next()? as char).to_digit(16)?;
                (high * 16 + low) as u8
            }
            byte if byte.is_ascii_alphanumeric()
                || matches!(byte, b'-' | b'_' | b'.' | b'*' | b'~') =>
            {
                byte
            }
            _ => return None,
        };
        decoded.push(byte);
    }
    String::from_utf8(decoded).ok()
}

impl IntoResponse for TokenFailure {
    fn into_response(self) -> Response {
        let (status, error) = match self {
            Self::InvalidRequest => (StatusCode::BAD_REQUEST, "invalid_request"),
            Self::InvalidClient => (StatusCode::UNAUTHORIZED, "invalid_client"),
            Self::UnsupportedFlow => (StatusCode::BAD_REQUEST, "unsupported_grant_type"),
            Self::Internal => {
                return super::ProblemError::generic(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "The request could not be completed.",
                )
                .into_response();
            }
        };
        let mut response = (
            status,
            [(header::PRAGMA, "no-cache")],
            Json(TokenProblem { error }),
        )
            .into_response();
        if status == StatusCode::UNAUTHORIZED {
            response.headers_mut().insert(
                header::WWW_AUTHENTICATE,
                HeaderValue::from_static("Basic realm=\"openangel\""),
            );
        }
        response
    }
}
