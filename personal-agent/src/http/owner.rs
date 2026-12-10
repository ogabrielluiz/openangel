use axum::{
    Extension, Json, Router,
    extract::{
        Path, Query, Request, State,
        rejection::{PathRejection, QueryRejection},
    },
    http::StatusCode,
    middleware::Next,
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use serde::Deserialize;

use super::{ProblemError, body, credential, limit_request_body};
use crate::{
    domain::*,
    store::{Change, Store},
    wire::owner::*,
};

#[derive(Clone)]
pub(super) struct Owner {
    store: Store,
}

impl Owner {
    pub(super) fn new(store: Store) -> Self {
        Self { store }
    }
}

async fn list_permissions(
    State(owner): State<Owner>,
    query: axum::extract::RawQuery,
) -> Result<Response, ProblemError> {
    #[derive(Deserialize)]
    struct Filter {
        status: Option<Status>,
    }
    let filter: Filter = serde_urlencoded::from_str(query.0.as_deref().unwrap_or_default())
        .map_err(|_| ProblemError::invalid("Invalid permission filter."))?;
    let (permissions, now) = owner.store.permissions(filter.status)?;
    Ok((
        StatusCode::OK,
        Json(PermissionList {
            permissions: permissions
                .iter()
                .map(|p| PermissionView::new(p, now))
                .collect(),
        }),
    )
        .into_response())
}

pub(super) fn router(owner: Owner) -> Router {
    Router::new()
        .route("/owner/clients", post(register))
        .route("/owner/notes", get(notes).post(add_note))
        .route("/owner/requests/{request}", get(show_request).post(decide))
        .route(
            "/owner/answers/{permission_id}",
            get(versions).post(revise).delete(withdraw),
        )
        .route("/owner/permissions", get(list_permissions))
        .route("/owner/permissions/{id}", delete(revoke))
        .route("/owner/history", get(history))
        .with_state(owner)
}

const OWNER_BODY_LIMIT: usize = 64 * 1024;

pub(super) async fn authorize(
    State((store, test_actions)): State<(Store, bool)>,
    mut request: Request,
    next: Next,
) -> Result<Response, ProblemError> {
    if !request.uri().path().starts_with("/owner/") {
        return Ok(next.run(request).await);
    }
    let token = credential(request.headers(), "Bearer").ok_or_else(ProblemError::missing_token)?;
    let change = store
        .authorize_owner(token)
        .ok_or_else(ProblemError::invalid_token)?;
    if !test_actions
        && request.method() == axum::http::Method::POST
        && request.uri().path().starts_with("/owner/requests/")
    {
        return Err(ProblemError::generic(
            StatusCode::NOT_FOUND,
            "Endpoint not found.",
        ));
    }
    request.extensions_mut().insert(change);
    limit_request_body(request, next, OWNER_BODY_LIMIT).await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Registration {
    client_id: String,
    name: String,
    return_address: String,
}

async fn register(
    State(owner): State<Owner>,
    Extension(change): Extension<Change>,
    input: Request,
) -> Result<Response, ProblemError> {
    let input: Registration = body(input).await?;
    let id = client_id(input.client_id)?;
    let name = Line::parse(input.name)
        .ok_or_else(|| ProblemError::invalid("Company name must be one nonblank line."))?;
    let address = ReturnAddress::parse(&input.return_address).ok_or_else(|| {
        ProblemError::invalid("Return address must use HTTPS or loopback HTTP and have no credentials, query, or fragment.")
    })?;
    Ok((
        StatusCode::CREATED,
        Json(RegistrationView {
            client_secret: owner.store.register(&change, &id, name, address)?,
            client_id: id.as_str(),
        }),
    )
        .into_response())
}

#[derive(Deserialize)]
struct TextBody {
    text: String,
}

async fn add_note(
    State(owner): State<Owner>,
    Extension(change): Extension<Change>,
    input: Request,
) -> Result<Response, ProblemError> {
    let input: TextBody = body(input).await?;
    if input.text.trim().is_empty() {
        return Err(ProblemError::invalid("Note text is required."));
    }
    Ok((
        StatusCode::CREATED,
        Json(NoteView::from(owner.store.add_note(&change, input.text)?)),
    )
        .into_response())
}

async fn notes(State(owner): State<Owner>) -> Result<Response, ProblemError> {
    Ok((
        StatusCode::OK,
        Json(Notes {
            notes: owner
                .store
                .notes()?
                .into_iter()
                .map(NoteView::from)
                .collect(),
        }),
    )
        .into_response())
}

pub(super) fn client_id(raw: String) -> Result<ClientId, ProblemError> {
    ClientId::parse(raw).ok_or_else(|| ProblemError::invalid("Invalid client identifier."))
}

pub(super) fn answer_text(text: String) -> Result<AnswerText, ProblemError> {
    let detail = if holds_default_ignorable(&text) {
        "Answer holds a character that a screen may leave out, such as a zero-width space or an emoji variation selector."
    } else {
        "Answer must be a nonempty line of at most 1000 Unicode code points."
    };
    AnswerText::parse(text).ok_or_else(|| ProblemError::invalid(detail))
}

async fn show_request(
    State(owner): State<Owner>,
    path: Result<Path<String>, PathRejection>,
) -> Result<Response, ProblemError> {
    let request = owner.store.request(&request_path(path)?)?;
    Ok((StatusCode::OK, Json(RequestView::new(&request))).into_response())
}

#[derive(Deserialize)]
#[serde(tag = "decision", rename_all = "camelCase", deny_unknown_fields)]
enum DecisionBody {
    Share { text: String, mode: ModeView },
    DoNotShare,
}

async fn decide(
    State(owner): State<Owner>,
    Extension(change): Extension<Change>,
    path: Result<Path<String>, PathRejection>,
    input: Request,
) -> Result<Response, ProblemError> {
    let id = request_path(path)?;
    let decision = match body::<DecisionBody>(input).await? {
        DecisionBody::Share { text, mode } => Decision::Share {
            text: answer_text(text)?,
            sharing: mode.into(),
            source: Approval::Typed,
        },
        DecisionBody::DoNotShare => Decision::DoNotShare,
    };
    let destination = owner.store.decide(&change, &id, decision)?;
    Ok((
        StatusCode::OK,
        Json(DecisionView {
            return_to: destination.as_str(),
        }),
    )
        .into_response())
}

fn request_path(path: Result<Path<String>, PathRejection>) -> Result<RequestId, ProblemError> {
    path.ok()
        .and_then(|Path(id)| RequestId::parse(id))
        .ok_or_else(ProblemError::request_unavailable)
}

async fn versions(
    State(owner): State<Owner>,
    path: Result<Path<String>, PathRejection>,
) -> Result<Response, ProblemError> {
    Ok((
        StatusCode::OK,
        Json(Versions {
            versions: owner
                .store
                .versions(&permission_path(path)?)?
                .into_iter()
                .map(VersionView::from)
                .collect(),
        }),
    )
        .into_response())
}

async fn revise(
    State(owner): State<Owner>,
    Extension(change): Extension<Change>,
    path: Result<Path<String>, PathRejection>,
    input: Request,
) -> Result<Response, ProblemError> {
    let version = owner.store.revise(
        &change,
        &permission_path(path)?,
        answer_text(body::<TextBody>(input).await?.text)?,
    )?;
    Ok((StatusCode::OK, Json(Revision { version })).into_response())
}

async fn withdraw(
    State(owner): State<Owner>,
    Extension(change): Extension<Change>,
    path: Result<Path<String>, PathRejection>,
) -> Result<Response, ProblemError> {
    owner.store.set_aside(&change, &permission_path(path)?)?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn revoke(
    State(owner): State<Owner>,
    Extension(change): Extension<Change>,
    path: Result<Path<String>, PathRejection>,
) -> Result<Response, ProblemError> {
    owner.store.revoke(&change, &permission_path(path)?)?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

fn permission_path(
    path: Result<Path<String>, PathRejection>,
) -> Result<PermissionId, ProblemError> {
    path.ok()
        .and_then(|Path(id)| PermissionId::parse(id))
        .ok_or_else(|| ProblemError::invalid("Invalid permission identifier."))
}

#[derive(Deserialize)]
struct HistoryQuery {
    after: Option<i64>,
    limit: Option<u32>,
}

async fn history(
    State(owner): State<Owner>,
    page: Result<Query<HistoryQuery>, QueryRejection>,
) -> Result<Response, ProblemError> {
    let Query(page) =
        page.map_err(|_| ProblemError::invalid("Invalid history pagination parameters."))?;
    let limit = page.limit.unwrap_or(50);
    let after = page.after.unwrap_or(0);
    if limit == 0 || after < 0 {
        return Err(ProblemError::invalid(
            "History needs a nonnegative row number and a positive limit.",
        ));
    }
    let history = owner.store.history(after, limit.min(100))?;
    // The owner response uses the same sorted object keys as before.
    let view = serde_json::to_value(HistoryView::new(&history)).expect("history view serializes");
    Ok((StatusCode::OK, Json(view)).into_response())
}
