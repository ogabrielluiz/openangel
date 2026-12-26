use std::{
    env,
    time::{Duration, Instant},
};

use chrono::{DateTime, Utc};
use openangel_conformance::{
    CONNECT_PATH, FORM, PERMISSION_PATH, PURPOSE, QUESTION, Result, TOKEN_PATH, TimeField, field,
    form_encode, identifier,
};
use reqwest::{Client, StatusCode, Url, header};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone)]
pub struct Remote {
    origin: String,
    id: String,
    secret: String,
    account: String,
    lasts: u32,
    stop_within: u32,
    valid_origin: bool,
    ask_client: Client,
    token_client: Client,
    read_client: Client,
    token: Option<Token>,
    faults: super::rules::Rules,
}

#[derive(Clone)]
struct Token {
    value: String,
    expires: Instant,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
    token_type: String,
    expires_in: u64,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    pub text: String,
    pub version: u64,
    pub use_by: DateTime<Utc>,
}

pub enum Reply {
    Active(Answer),
    Empty,
    Revoked,
    Expired,
}

pub struct Request {
    pub handle: String,
    pub decide_by: DateTime<Utc>,
}

pub enum ReadQuery<'a> {
    First(&'a str),
    Later(u64),
}

pub enum ReadResult {
    Valid(Reply),
    Missing,
    Unusable,
}

impl Remote {
    pub fn registration(&self) -> [&str; 5] {
        [&self.origin, &self.id, &self.account, QUESTION, PURPOSE]
    }

    pub fn from_env(
        token_client: Client,
        read_client: Client,
        ask_client: Client,
        faults: super::rules::Rules,
    ) -> Result<Self> {
        let origin = env::var("OA_PERSONAL_AGENT_URL")?;
        let valid_origin = Url::parse(&origin).is_ok_and(|url| {
            let loopback = match url.host() {
                Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
                Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
                _ => false,
            };
            (url.scheme() == "https"
                || (url.scheme() == "http" && (loopback || faults.allow_insecure_origin)))
                && url.host().is_some()
                && url.username().is_empty()
                && url.password().is_none()
                && url.path() == "/"
                && url.query().is_none()
                && url.fragment().is_none()
        });
        let id = env::var("OA_CLIENT_ID")?;
        if !identifier(&id) {
            return Err("invalid client identifier".into());
        }
        Ok(Self {
            origin,
            valid_origin,
            id: form_encode(&id),
            secret: form_encode(&env::var("OA_CLIENT_SECRET")?),
            account: if faults.wrong_account {
                "another@mail.example".into()
            } else {
                env::var("OA_ACCOUNT")?
            },
            lasts: env::var("OA_LASTS_SECONDS")
                .unwrap_or_else(|_| "3600".into())
                .parse()?,
            stop_within: env::var("OA_STOP_WITHIN_SECONDS")
                .unwrap_or_else(|_| "3600".into())
                .parse()?,
            token_client,
            read_client,
            ask_client,
            token: None,
            faults,
        })
    }

    async fn token(&mut self) -> Option<&str> {
        if self
            .token
            .as_ref()
            .is_none_or(|token| Instant::now() >= token.expires)
        {
            let started = Instant::now();
            let response = self
                .token_client
                .post(format!("{}{TOKEN_PATH}", self.origin))
                .basic_auth(&self.id, Some(&self.secret))
                .header(header::CONTENT_TYPE, FORM)
                .body("grant_type=client_credentials")
                .send()
                .await
                .ok()?;
            if response.status() != StatusCode::OK {
                return None;
            }
            let body: TokenResponse = read_json(response).await?;
            if !body.token_type.eq_ignore_ascii_case("Bearer")
                || body.access_token.is_empty()
                || body.expires_in == 0
            {
                return None;
            }
            self.token = Some(Token {
                value: body.access_token,
                expires: started.checked_add(Duration::from_secs(body.expires_in))?,
            });
        }
        self.token.as_ref().map(|token| token.value.as_str())
    }

    pub async fn refresh_token(&mut self) {
        self.token = None;
        self.token().await;
    }

    /// The personal agent's origin in the one form that its returns use. Empty when it is not a URL.
    pub fn issuer(&self) -> String {
        Url::parse(&self.origin)
            .map_or_else(|_| String::new(), |url| url.origin().ascii_serialization())
    }

    pub fn valid_origin(&self) -> bool {
        self.valid_origin
    }

    pub fn connect_url(&self, handle: &str) -> String {
        format!("{}{CONNECT_PATH}{handle}", self.origin)
    }

    async fn exchange(
        &mut self,
        request: reqwest::RequestBuilder,
        asking: bool,
    ) -> Option<reqwest::Response> {
        let mut retries = self.faults.retries(asking);
        loop {
            if self.token().await.is_none()
                && (!self.faults.retry_refused_token || self.token().await.is_none())
            {
                if asking && self.faults.ask_without_token {
                    request.send().await.ok()?;
                }
                return None;
            }
            let token = self.token.as_ref()?.value.as_str();
            let response = request.try_clone()?.bearer_auth(token).send().await.ok()?;
            if response.status() != StatusCode::UNAUTHORIZED {
                return Some(response);
            }
            self.token = None;
            retries = retries.checked_sub(1)?;
        }
    }

    pub async fn ask(&mut self) -> Option<Request> {
        if !self.valid_origin {
            return None;
        }
        let request = self
            .ask_client
            .post(format!("{}{PERMISSION_PATH}", self.origin))
            .json(&serde_json::json!({
                "question": QUESTION, "purpose": PURPOSE, "account": self.account,
                "lastsSeconds": self.lasts, "stopWithinSeconds": self.stop_within,
            }));
        let response = self.exchange(request, true).await?;
        if response.status() != StatusCode::CREATED {
            return None;
        }
        let value: Value = read_json(response).await?;
        if self.faults.reject_ask_extra
            && value
                .as_object()?
                .keys()
                .any(|key| !matches!(key.as_str(), "request" | "decideBy"))
        {
            return None;
        }
        let handle = self.faults.ask_handle(field(&value, "request").ok()?)?;
        let decide_by =
            super::validation::time(&value["decideBy"], TimeField::DecideBy, self.faults)?;
        Some(Request {
            handle: handle.to_owned(),
            decide_by,
        })
    }

    pub async fn read(&mut self, permission: &str, query: ReadQuery<'_>) -> ReadResult {
        let mut url = match Url::parse(&format!("{}{PERMISSION_PATH}/", self.origin)) {
            Ok(url) => url,
            Err(_) => return ReadResult::Unusable,
        };
        let Ok(mut segments) = url.path_segments_mut() else {
            return ReadResult::Unusable;
        };
        segments.pop_if_empty().push(permission);
        drop(segments);
        let first = matches!(query, ReadQuery::First(_));
        let (key, value) = match query {
            ReadQuery::First(handle) => ("request", handle.to_owned()),
            ReadQuery::Later(version) => ("received", version.to_string()),
        };
        let request = self.read_client.get(format!("{url}?{key}={value}"));
        let Some(response) = self.exchange(request, false).await else {
            return ReadResult::Unusable;
        };
        let status = response.status();
        if self.faults.require_json_media_type
            && response
                .headers()
                .get(header::CONTENT_TYPE)
                .is_some_and(|value| value != "application/json")
        {
            return ReadResult::Unusable;
        }
        let body = if status == StatusCode::OK {
            read_json(response).await
        } else {
            None
        };
        match super::validation::decode(self.faults, status, body, first) {
            Some(reply) => ReadResult::Valid(reply),
            None if status == StatusCode::NOT_FOUND => ReadResult::Missing,
            None => ReadResult::Unusable,
        }
    }
}

async fn read_json<T: serde::de::DeserializeOwned>(mut response: reqwest::Response) -> Option<T> {
    const MAX_REPLY_BYTES: usize = 256 * 1024;
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if chunk.len() > MAX_REPLY_BYTES - body.len() {
            return None;
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body).ok()
}
