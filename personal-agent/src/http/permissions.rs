use axum::{
    Json, Router,
    extract::{Path, RawQuery, Request as HttpRequest, State, rejection::PathRejection},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::{Deserialize, Serialize};

use super::{ProblemError, bearer, json_object};
use crate::{
    domain::*,
    store::{CompanyStore, Failure},
    wire::PermissionResponse,
};

pub(super) fn router(store: CompanyStore) -> Router {
    Router::new()
        .route("/openangel/permissions", post(ask))
        .route(
            "/openangel/permissions/{id}",
            get(read).head(|| async {
                ProblemError::generic(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed.")
            }),
        )
        .with_state(store)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RequestBody {
    question: String,
    purpose: String,
    account: String,
    lasts_seconds: i64,
    stop_within_seconds: i64,
}

impl RequestBody {
    fn validate(self) -> Option<RequestDetails> {
        if [&self.question, &self.purpose, &self.account]
            .iter()
            .any(|member| holds_default_ignorable(member))
        {
            return None;
        }
        Some(RequestDetails {
            question: Question::parse(self.question)?,
            purpose: Purpose::parse(self.purpose)?,
            account: Account::parse(self.account)?,
            terms: Terms::parse(self.lasts_seconds, self.stop_within_seconds)?,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Requested<'a> {
    request: &'a RequestId,
    decide_by: Timestamp,
}

async fn ask(
    State(store): State<CompanyStore>,
    request: HttpRequest,
) -> Result<Response, ProblemError> {
    let client = store.authenticate(&bearer(request.headers())?)?;
    let invalid_body = || {
        ProblemError::generic(
            StatusCode::BAD_REQUEST,
            "Expected a JSON object with the request members.",
        )
    };
    let bytes = super::read_body(request, |kind| kind.essence_str() == "application/json")
        .await
        .map_err(|error| match error {
            super::BodyError::MediaType => ProblemError::generic(
                StatusCode::BAD_REQUEST,
                "Expected an application/json body.",
            ),
            super::BodyError::Unreadable => invalid_body(),
        })?;
    let body: RequestBody = json_object(&bytes).ok_or_else(invalid_body)?;
    let details = body.validate().ok_or_else(|| {
        ProblemError::generic(StatusCode::BAD_REQUEST, "Invalid request members.")
    })?;
    let request = store.create_request(client, details)?;
    Ok((
        StatusCode::CREATED,
        Json(Requested {
            request: &request.id,
            decide_by: request.decide_by,
        }),
    )
        .into_response())
}

async fn read(
    State(store): State<CompanyStore>,
    headers: HeaderMap,
    path: Result<Path<String>, PathRejection>,
    RawQuery(query): RawQuery,
) -> Result<Response, ProblemError> {
    let client = store.authenticate(&bearer(&headers)?)?;
    let id = path
        .ok()
        .and_then(|Path(id)| PermissionId::parse(id))
        .ok_or(Failure::Denied)?;
    let proof = query
        .as_deref()
        .and_then(read_proof)
        .ok_or(Failure::Denied)?;
    let read = store.read(&client, &id, proof)?;
    Ok(Json(PermissionResponse::new(
        &read.permission,
        read.status,
        read.answer.as_ref(),
    ))
    .into_response())
}

fn read_proof(query: &str) -> Option<ReadProof> {
    let pairs: Vec<(String, String)> = serde_urlencoded::from_str(query).ok()?;
    let [(name, value)]: [(String, String); 1] = pairs.try_into().ok()?;
    match name.as_str() {
        "request" => RequestId::parse(value).map(ReadProof::Request),
        "received" => VersionNumber::parse(&value).map(ReadProof::Received),
        _ => None,
    }
}
