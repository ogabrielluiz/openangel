use std::borrow::Cow;

use axum::{
    Json,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};

use crate::{domain::PermissionId, store::Failure, wire::Problem};

pub(super) struct ProblemError {
    status: StatusCode,
    detail: Cow<'static, str>,
    challenge: Option<&'static str>,
}

impl ProblemError {
    pub(super) fn generic(status: StatusCode, detail: impl Into<Cow<'static, str>>) -> Self {
        Self {
            status,
            detail: detail.into(),
            challenge: None,
        }
    }

    /// Rule 7: the person learns that this one had ended, and where the sharing goes on.
    pub(super) fn nothing_stopped(newer: &PermissionId) -> Self {
        let newer = newer.as_str();
        Self::generic(
            StatusCode::CONFLICT,
            format!(
                "Nothing was stopped, because this permission had already ended. The newer permission {newer} for the same question goes on."
            ),
        )
    }

    pub(super) fn request_unavailable() -> Self {
        Self::generic(StatusCode::NOT_FOUND, "Nothing to decide.")
    }

    pub(super) fn invalid(detail: &'static str) -> Self {
        Self::generic(StatusCode::UNPROCESSABLE_ENTITY, detail)
    }

    pub(super) fn missing_token() -> Self {
        Self {
            status: StatusCode::UNAUTHORIZED,
            detail: "A valid bearer token is required.".into(),
            challenge: Some("Bearer"),
        }
    }

    pub(super) fn invalid_token() -> Self {
        Self {
            challenge: Some("Bearer error=\"invalid_token\""),
            ..Self::missing_token()
        }
    }

    fn internal() -> Self {
        Self::generic(
            StatusCode::INTERNAL_SERVER_ERROR,
            "The request could not be completed.",
        )
    }
}

impl From<Failure> for ProblemError {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::RequestUnavailable => Self::request_unavailable(),
            Failure::Denied => Self::generic(StatusCode::NOT_FOUND, "Permission unavailable."),
            Failure::Conflict => Self::generic(StatusCode::CONFLICT, "Client already exists."),
            Failure::Unauthorized => Self::invalid_token(),
            Failure::TooManyOpenRequests => Self::generic(
                StatusCode::TOO_MANY_REQUESTS,
                "This company has too many open requests.",
            ),
            Failure::NewestLost => Self::generic(
                StatusCode::SERVICE_UNAVAILABLE,
                "The answer is not available now. Try again later.",
            ),
            #[cfg(feature = "request-retry")]
            Failure::RetryStorageFull => Self::generic(
                StatusCode::SERVICE_UNAVAILABLE,
                "Cannot store another retry reply for this company yet.",
            ),
            Failure::Internal => Self::internal(),
        }
    }
}

impl IntoResponse for ProblemError {
    fn into_response(self) -> Response {
        let value = Problem {
            kind: "about:blank",
            title: self.status.canonical_reason().unwrap_or("Request failed"),
            status: self.status.as_u16(),
            detail: &self.detail,
        };
        let mut response = (
            self.status,
            [(header::CONTENT_TYPE, "application/problem+json")],
            Json(value),
        )
            .into_response();
        if let Some(challenge) = self.challenge {
            response.headers_mut().insert(
                header::WWW_AUTHENTICATE,
                HeaderValue::from_static(challenge),
            );
        }
        response
    }
}
