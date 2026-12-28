//! The person's browser, for the two players of the personal agent. agents.py puts this file beside the one that it compiles.

use crate::support::Server;
use chrono::{DateTime, TimeDelta, Utc};
use openangel_agent::ports::Clock;
use reqwest::{Method, header};

// ---- What a page has

/// What the page says up to the next `"`, without the escapes that the agent puts into a text.
fn quoted(rest: &str) -> String {
    let escapes = [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#x27;", "'"),
        ("&amp;", "&"), // the last one, because a text can have an escape in it
    ];
    let said = rest.split('"').next().unwrap().to_owned();
    escapes
        .iter()
        .fold(said, |text, (escape, sign)| text.replace(escape, sign))
}

/// The values of all fields with this name.
pub fn fields_in(markup: &str, name: &str) -> Vec<String> {
    let marker = format!("name=\"{name}\" value=\"");
    markup.split(&marker).skip(1).map(quoted).collect()
}

/// The value of the first field with this name.
pub fn field_in(markup: &str, name: &str) -> Option<String> {
    fields_in(markup, name).into_iter().next()
}

/// The sentences of the draft on a decision page.
pub fn draft_in(markup: &str) -> Vec<String> {
    let marker = "aria-label=\"Send: ";
    markup.split(marker).skip(1).map(quoted).collect()
}

/// The page's form for this path.
fn form_in<'a>(markup: &'a str, path: &str) -> Option<&'a str> {
    let (_, form) = markup.split_once(&format!("action=\"{path}\">"))?;
    form.split("</form>").next()
}

/// What a browser posts to this path: the hidden fields of the page's form for it, and what the person chose.
pub fn filled_form(markup: &str, path: &str, chosen: &[(&str, String)]) -> String {
    let hidden = form_in(markup, path)
        .expect("the page has no form for this path")
        .split("type=\"hidden\" name=\"")
        .skip(1)
        .map(|field| field.split_once("\" value=\"").unwrap())
        .map(|(name, value)| (name, quoted(value)));
    let fields: Vec<_> = hidden.chain(chosen.iter().cloned()).collect();
    serde_urlencoded::to_string(fields).unwrap()
}

/// A text that waits for the person on the page of a permission.
#[derive(Clone, PartialEq)]
pub struct Waiting {
    /// What the agent calls this text
    pub id: String,
    pub text: String,
    /// The button beside "Send": "drop", or "aside" if the store has lost a newer text
    pub no: &'static str,
    path: String,
    form: String,
}

// ---- The browser

pub struct Shown {
    pub status: u16,
    pub refresh: String,
    pub markup: String,
}

/// A new one has no session yet.
#[derive(Default)]
pub struct Browser {
    cookie: String,
    signed_in_at: DateTime<Utc>,
}

impl Browser {
    /// Whether the next visit signs in again. A session lasts for twelve hours, and this browser gets a new one after eleven.
    pub fn needs_sign_in(&self, server: &Server) -> bool {
        server.clock.now() - self.signed_in_at > TimeDelta::hours(11)
    }

    async fn sign_in(&mut self, server: &Server) {
        let code = std::fs::read_to_string(server.data.path().join("sign-in-code")).unwrap();
        let body = serde_urlencoded::to_string([("code", code.trim()), ("next", "/")]).unwrap();
        let reply = server.http.page(Method::POST, "/sign-in");
        let reply = reply
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(body);
        let reply = reply.send().await.unwrap();
        assert_eq!(reply.status(), 303);
        let cookie = reply.headers()[header::SET_COOKIE].to_str().unwrap();
        self.cookie = cookie.split(';').next().unwrap().into();
        self.signed_in_at = server.clock.now();
    }

    pub async fn visit(
        &mut self,
        server: &Server,
        method: Method,
        path: &str,
        form: Option<String>,
    ) -> Shown {
        if self.needs_sign_in(server) {
            self.sign_in(server).await;
        }
        let mut request = server
            .http
            .page(method, path)
            .header(header::COOKIE, &self.cookie);
        if let Some(form) = form {
            request = request
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(form);
        }
        let reply = request.send().await.unwrap();
        let status = reply.status().as_u16();
        let refresh = reply
            .headers()
            .get("refresh")
            .map_or("", |value| value.to_str().unwrap())
            .to_owned();
        Shown {
            status,
            refresh,
            markup: reply.text().await.unwrap(),
        }
    }

    /// The person opens the page of a permission. This returns the text that waits there.
    pub async fn waiting(&mut self, server: &Server, permission: &str) -> Option<Waiting> {
        let page = format!("/permissions/{permission}");
        let shown = self.visit(server, Method::GET, &page, None).await;
        let path = format!("{page}/held");
        let form = form_in(&shown.markup, &path)?;
        let buttons = fields_in(form, "held");
        let mut sorted: Vec<&str> = buttons.iter().map(String::as_str).collect();
        sorted.sort();
        let no = match sorted[..] {
            ["drop", "send"] => "drop",
            ["aside", "send"] => "aside",
            _ => panic!("the buttons beside a text that waits are {buttons:?}"),
        };
        Some(Waiting {
            id: field_in(form, "text").expect("the form has no id of the text"),
            text: field_in(form, "words").expect("the form has no words"),
            no,
            form: filled_form(&shown.markup, &path, &[]),
            path,
        })
    }

    /// The person presses a button beside that text: "send", or the one that refuses it.
    pub async fn press(&mut self, server: &Server, waiting: &Waiting, button: &str) -> Shown {
        let form = format!("{}&held={button}", waiting.form);
        self.visit(server, Method::POST, &waiting.path, Some(form))
            .await
    }
}
