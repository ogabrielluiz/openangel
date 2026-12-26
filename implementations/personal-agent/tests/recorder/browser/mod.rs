use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use openangel_agent::ports::{DraftFuture, DraftNote, DraftOutput, Drafter};
use reqwest::{Method, Response, header};

use crate::support::*;

mod choice;
mod drafting;
mod headers;
mod model;
mod notes;
mod pages;
mod permission;
mod restore;
mod session;

const FIRST: &str = "I like Thai curries and noodle soups for lunch.";
const SECOND: &str = "I usually enjoy extra heat.";
const CONNECT: &str = "/openangel/connect/";
/// Keep current with the box cleared. A new text can take effect before the person has seen it.
const UNSEEN: &str = "mode=current&see-first=no";

struct Script {
    calls: AtomicUsize,
    lines: Vec<String>,
}

impl Script {
    fn new(lines: &[&str]) -> Arc<Self> {
        Arc::new(Self {
            calls: AtomicUsize::new(0),
            lines: lines.iter().map(|line| (*line).into()).collect(),
        })
    }
}

impl Drafter for Script {
    fn draft(&self, _: &str, _: &str, _: &[DraftNote]) -> DraftFuture<'_> {
        Box::pin(async {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(DraftOutput::File(self.lines.clone()))
        })
    }
}

struct Visit {
    server: Server,
    cookie: String,
}

impl Visit {
    async fn start(script: Arc<dyn Drafter>) -> Self {
        Self::sign_in(Server::start_browser(script).await).await
    }

    async fn sign_in(server: Server) -> Self {
        let cookie = signed_in_cookie(&server.http, &code(&server)).await;
        Self { server, cookie }
    }

    fn http(&self) -> &Http {
        &self.server.http
    }

    async fn get(&self, path: &str) -> Response {
        self.http()
            .page(Method::GET, path)
            .header(header::COOKIE, &self.cookie)
            .send()
            .await
            .unwrap()
    }

    async fn post(&self, path: &str, body: &str) -> Response {
        self.http()
            .page(Method::POST, path)
            .header(header::COOKIE, &self.cookie)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(body.to_owned())
            .send()
            .await
            .unwrap()
    }
}

fn code(server: &Server) -> String {
    std::fs::read_to_string(server.data.path().join("sign-in-code"))
        .unwrap()
        .trim()
        .to_owned()
}

pub(super) async fn signed_in_cookie(http: &Http, code: &str) -> String {
    let response = sign_in_http(http, code, "/").await;
    assert_eq!(response.status(), 303);
    response.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned()
}

async fn sign_in(server: &Server, code: &str, next: &str) -> Response {
    sign_in_http(&server.http, code, next).await
}

async fn sign_in_http(http: &Http, code: &str, next: &str) -> Response {
    http.page(Method::POST, "/sign-in")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(serde_urlencoded::to_string([("code", code), ("next", next)]).unwrap())
        .send()
        .await
        .unwrap()
}

async fn page(response: Response, status: u16) -> String {
    assert_eq!(response.status(), status);
    response.text().await.unwrap()
}

fn posted<'a>(markup: &'a str, name: &str) -> Option<&'a str> {
    let (_, rest) = markup.split_once(&format!("name=\"{name}\" value=\""))?;
    rest.split('"').next()
}

fn csrf(markup: &str) -> &str {
    posted(markup, "csrf").unwrap()
}

fn preview_id(markup: &str) -> &str {
    posted(markup, "preview").unwrap()
}

fn checked_preview(markup: &str) -> String {
    format!("csrf={}&preview={}", csrf(markup), preview_id(markup))
}

fn held_id(markup: &str) -> &str {
    posted(markup, "text").unwrap()
}

/// Presses a button beside the waiting text, on a page that can be out of date.
async fn press(visit: &Visit, path: &str, markup: &str, action: &str) -> Response {
    let hidden = ["csrf", "text", "words", "newest-note"];
    let hidden = hidden.map(|name| (name, unescaped(posted(markup, name).unwrap())));
    let hidden = serde_urlencoded::to_string(hidden).unwrap();
    assert!(markup.contains(&format!("name=\"held\" value=\"{action}\"")));
    let form = format!("{hidden}&held={action}");
    visit.post(&format!("{path}/held"), &form).await
}

/// The value that a browser takes from the markup.
fn unescaped(value: &str) -> String {
    let value = value.replace("&lt;", "<").replace("&gt;", ">");
    let value = value.replace("&quot;", "\"").replace("&#x27;", "'");
    value.replace("&amp;", "&")
}

async fn decide(visit: &Visit, path: &str, markup: &str, action: &str) {
    assert_eq!(press(visit, path, markup, action).await.status(), 303);
}

async fn within<T>(future: impl Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(1), future)
        .await
        .expect("operation exceeded one second")
}

async fn writing(visit: &Visit, path: &str) -> String {
    let response = within(visit.get(path)).await;
    assert_eq!(response.headers()[header::REFRESH], "2");
    let markup = page(response, 200).await;
    assert!(markup.contains("Your agent is writing a draft from your notes."));
    assert!(markup.contains("<fieldset class=\"opts\" disabled>"));
    markup
}
