use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::Duration,
};

use crate::error::Result;
use axum::{
    Json, Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use openangel_conformance::{Call, FORM, Finding, RequestIssue};
use serde_json::{Value, json};
use tokio::{net::TcpListener, task::JoinHandle, time::sleep};

use crate::observe::{Log, REDIRECT_PATH, RequestRecord};

pub const ID: &str = "company_example";
pub const SECRET: &str = "secret +:% β";
pub use openangel_conformance::{SCRIPT_PERMISSION as PERMISSION, SCRIPT_REQUEST as REQUEST};

pub struct Reply {
    delay: Duration,
    body: ReplyBody,
}

enum ReplyBody {
    WithMedia(Value, &'static str),
    Json(Value),
    Status(StatusCode),
    NotJson,
    Redirect,
    SameRedirect,
    Slow,
    Drip,
}

impl Reply {
    const fn new(body: ReplyBody) -> Self {
        Self {
            delay: Duration::ZERO,
            body,
        }
    }
    pub fn delayed(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }
    pub fn json(value: Value) -> Self {
        Self::new(ReplyBody::Json(value))
    }
    pub fn status(status: StatusCode) -> Self {
        Self::new(ReplyBody::Status(status))
    }
    pub fn with_media(value: Value, media: &'static str) -> Self {
        Self::new(ReplyBody::WithMedia(value, media))
    }
    pub const UNAUTHORIZED: Self = Self::new(ReplyBody::Status(StatusCode::UNAUTHORIZED));
    pub const NOT_JSON: Self = Self::new(ReplyBody::NotJson);
    pub const REDIRECT: Self = Self::new(ReplyBody::Redirect);
    pub const SAME_REDIRECT: Self = Self::new(ReplyBody::SameRedirect);
    pub const SLOW: Self = Self::new(ReplyBody::Slow);
    pub const DRIP: Self = Self::new(ReplyBody::Drip);
}

#[derive(Clone)]
struct Server {
    data: Arc<Mutex<Data>>,
    log: Log,
    redirect: String,
}

#[derive(Default)]
struct Data {
    token_replies: VecDeque<Reply>,
    reads: VecDeque<Reply>,
    asks: VecDeque<Reply>,

    tokens: usize,
}

pub struct Script {
    pub origin: String,
    server: Server,
    pub log: Log,
    tasks: [JoinHandle<()>; 2],
}

impl Script {
    pub async fn start(
        tokens: impl IntoIterator<Item = Reply>,
        reads: impl IntoIterator<Item = Reply>,
    ) -> Result<Self> {
        let target = TcpListener::bind("127.0.0.1:0").await?;
        let redirect = format!("http://{}{REDIRECT_PATH}", target.local_addr()?);
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let origin = format!("http://{}", listener.local_addr()?);
        let server = Server {
            data: Arc::new(Mutex::new(Data {
                token_replies: tokens.into_iter().collect(),
                reads: reads.into_iter().collect(),
                ..Data::default()
            })),
            log: Log::default(),
            redirect,
        };
        let target_state = server.clone();
        let target_task = tokio::spawn(async move {
            let app = Router::new().fallback(receive).with_state(target_state);
            let _ = axum::serve(target, app).await;
        });
        let app = Router::new().fallback(receive).with_state(server.clone());
        let server_task = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Ok(Self {
            origin,
            log: server.log.clone(),
            server,
            tasks: [target_task, server_task],
        })
    }

    pub fn extend(&self, replies: impl IntoIterator<Item = Reply>) {
        self.server.data.lock().unwrap().reads.extend(replies);
    }

    pub fn asks(&self, replies: impl IntoIterator<Item = Reply>) {
        self.server.data.lock().unwrap().asks.extend(replies);
    }

    pub fn reads_complete(&self) -> Result<()> {
        self.log.issues()?;
        let remaining = self.server.data.lock().unwrap().reads.len();
        if remaining != 0 {
            return Err(Finding::MissingReads(remaining).into());
        }
        Ok(())
    }
}

impl Drop for Script {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

async fn receive(
    State(server): State<Server>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    bytes: Bytes,
) -> Response {
    let record = RequestRecord::new(&method, &uri, &headers);
    let call = record.call.clone();
    let index = server.log.record(record);
    let response = match call {
        Call::Token => token(&server, index, &headers, &bytes).await,
        Call::Ask(_) => ask(&server, index, &headers, &bytes).await,
        Call::Read { .. } => read(&server, index, &headers).await,
        Call::RedirectTarget => StatusCode::BAD_GATEWAY.into_response(),
        Call::Unknown => {
            server.log.issue(index, RequestIssue::Route);
            StatusCode::NOT_FOUND.into_response()
        }
    };
    server.log.answered(index);
    response
}

fn valid_basic(encoded: &str) -> bool {
    let Ok(bytes) = STANDARD.decode(encoded) else {
        return false;
    };
    std::str::from_utf8(&bytes)
        .ok()
        .and_then(|value| value.split_once(':'))
        .is_some_and(|(id, secret)| form_component(id, ID) && form_component(secret, SECRET))
}

fn form_component(encoded: &str, expected: &str) -> bool {
    let mut bytes = encoded.bytes();
    while let Some(byte) = bytes.next() {
        match byte {
            b'%' if bytes.next().is_some_and(|byte| byte.is_ascii_hexdigit())
                && bytes.next().is_some_and(|byte| byte.is_ascii_hexdigit()) => {}
            b'-' | b'.' | b'_' | b'*' | b'~' | b'+' => {}
            byte if byte.is_ascii_alphanumeric() => {}
            _ => return false,
        }
    }

    let field = format!("value={encoded}");
    url::form_urlencoded::parse(field.as_bytes()).any(|(_, value)| value == expected)
}

async fn token(server: &Server, index: usize, headers: &HeaderMap, bytes: &[u8]) -> Response {
    let response = {
        let mut data = server.data.lock().unwrap();

        let authorization = headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok());
        let valid_basic = authorization
            .and_then(|value| value.split_once(' '))
            .is_some_and(|(scheme, value)| {
                scheme.eq_ignore_ascii_case("Basic") && valid_basic(value.trim_start_matches(' '))
            });
        let media = headers
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse::<mime::Mime>().ok());
        let form = url::form_urlencoded::parse(bytes);
        if !valid_basic
            || media.is_none_or(|media| media.essence_str() != FORM)
            || !form
                .filter(|(key, _)| key == "grant_type")
                .map(|(_, value)| value)
                .eq(["client_credentials"])
        {
            server.log.issue(index, RequestIssue::TokenCredentials);
            return StatusCode::UNAUTHORIZED.into_response();
        }
        if let Some(reply) = data.token_replies.pop_front() {
            reply
        } else {
            data.tokens += 1;
            return Json(json!({
                "access_token": format!("oa_script_{}", data.tokens),
                "token_type": "Bearer",
                "expires_in": 3600,
            }))
            .into_response();
        }
    };
    respond(server, response, StatusCode::OK).await
}

fn bearer(headers: &HeaderMap, data: &Data) -> Option<usize> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split_once(' '))
        .filter(|(scheme, _)| scheme.eq_ignore_ascii_case("Bearer"))
        .and_then(|(_, value)| value.trim_start_matches(' ').strip_prefix("oa_script_"))
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|number| (1..=data.tokens).contains(number))
}

async fn ask(server: &Server, index: usize, headers: &HeaderMap, bytes: &[u8]) -> Response {
    let reply = {
        let mut data = server.data.lock().unwrap();

        if bearer(headers, &data).is_none() {
            server.log.issue(index, RequestIssue::AskBearer);
            return StatusCode::UNAUTHORIZED.into_response();
        };

        let media = headers
            .get(header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok());
        if !media.is_some_and(|value| {
            value
                .parse::<mime::Mime>()
                .is_ok_and(|media| media.essence_str() == "application/json")
        }) || serde_json::from_slice::<Value>(bytes)
            .ok()
            .is_none_or(|body| !body.is_object())
        {
            server.log.issue(index, RequestIssue::AskBody);
            return StatusCode::BAD_REQUEST.into_response();
        }
        data.asks.pop_front().unwrap_or_else(|| {
            Reply::json(json!({
                "request": REQUEST,
                "decideBy": openangel_conformance::now() + chrono::TimeDelta::minutes(2),
            }))
        })
    };
    respond(server, reply, StatusCode::CREATED).await
}

async fn read(server: &Server, index: usize, headers: &HeaderMap) -> Response {
    let response = {
        let mut data = server.data.lock().unwrap();

        if bearer(headers, &data).is_none() {
            server.log.issue(index, RequestIssue::ReadBearer);
            return StatusCode::UNAUTHORIZED.into_response();
        };

        data.reads
            .pop_front()
            .unwrap_or(Reply::status(StatusCode::INTERNAL_SERVER_ERROR))
    };
    respond(server, response, StatusCode::OK).await
}

async fn respond(server: &Server, reply: Reply, status: StatusCode) -> Response {
    if !reply.delay.is_zero() {
        sleep(reply.delay).await;
    }
    match reply.body {
        ReplyBody::WithMedia(value, media) => {
            (status, [(header::CONTENT_TYPE, media)], value.to_string()).into_response()
        }
        ReplyBody::Json(value) => (status, Json(value)).into_response(),
        ReplyBody::Status(status) => (
            status,
            [(header::CONTENT_TYPE, "application/problem+json")],
            "{}",
        )
            .into_response(),
        ReplyBody::NotJson => (
            status,
            [(header::CONTENT_TYPE, "application/json")],
            "not JSON",
        )
            .into_response(),
        ReplyBody::Redirect => (
            StatusCode::TEMPORARY_REDIRECT,
            [(header::LOCATION, &server.redirect)],
        )
            .into_response(),
        ReplyBody::SameRedirect => (
            StatusCode::TEMPORARY_REDIRECT,
            [(header::LOCATION, REDIRECT_PATH)],
        )
            .into_response(),
        ReplyBody::Slow => {
            sleep(Duration::from_secs(4)).await;
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
        ReplyBody::Drip => {
            let chunks = futures_util::stream::unfold(0, |index| async move {
                let byte = *b"{}   ".get(index)?;
                if index > 0 {
                    sleep(Duration::from_secs(1)).await;
                }
                Some((
                    Ok::<_, std::convert::Infallible>(Bytes::from(vec![byte])),
                    index + 1,
                ))
            });
            (
                status,
                [(header::CONTENT_TYPE, "application/json")],
                axum::body::Body::from_stream(chunks),
            )
                .into_response()
        }
    }
}
