use crate::observe::{Log, RequestRecord};
use axum::{
    Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, Method, StatusCode, Uri, header},
    response::{IntoResponse, Response},
};

use crate::error::Result;
use reqwest::Client;
use tokio::{net::TcpListener, task::JoinHandle};

#[derive(Clone)]
struct Forward {
    http: Client,
    upstream: String,
    log: Log,
}

pub struct Relay {
    pub origin: String,
    pub log: Log,
    task: JoinHandle<()>,
}

impl Relay {
    pub async fn start(http: Client, upstream: String) -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let origin = format!("http://{}", listener.local_addr()?);
        let forward = Forward {
            http,
            upstream,
            log: Log::default(),
        };
        let app = Router::new().fallback(relay).with_state(forward.clone());
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Ok(Self {
            origin,
            log: forward.log,
            task,
        })
    }

    pub async fn stop(&mut self) {
        self.task.abort();
        let _ = (&mut self.task).await;
    }
}

impl Drop for Relay {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn relay(
    State(forward): State<Forward>,
    method: Method,
    uri: Uri,
    mut headers: HeaderMap,
    bytes: Bytes,
) -> Response {
    let index = forward
        .log
        .record(RequestRecord::new(&method, &uri, &headers));
    headers.remove(header::HOST);
    headers.remove(header::CONNECTION);
    let response = forward
        .http
        .request(method, format!("{}{uri}", forward.upstream))
        .headers(headers)
        .body(bytes)
        .send()
        .await;
    let Ok(response) = response else {
        return StatusCode::BAD_GATEWAY.into_response();
    };
    let status = response.status();
    let mut headers = response.headers().clone();
    headers.remove(header::CONNECTION);
    headers.remove(header::TRANSFER_ENCODING);
    headers.insert(
        header::CONNECTION,
        header::HeaderValue::from_static("close"),
    );
    let body = response.bytes().await;
    forward.log.answered(index);
    match body {
        Ok(bytes) => (status, headers, bytes).into_response(),
        Err(_) => StatusCode::BAD_GATEWAY.into_response(),
    }
}
