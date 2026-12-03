mod prompt;

pub(crate) use prompt::{LINE_BREAKS, NOTE_CHARS, NOTE_LIMIT, one_line};

use std::{fmt, path::Path};

use clap::ValueEnum;
use reqwest::{Client, header, redirect::Policy};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;
use url::Url;

use crate::{
    DraftEndpoint, json_object,
    ports::{
        CheckFuture, Checker, CitedSentence, DraftFuture, DraftNote, DraftOutput, Drafter,
        PortFailure, Verdict,
    },
};

#[derive(Clone, Copy, ValueEnum)]
pub enum DraftEffort {
    None,
    Minimal,
    Low,
    Medium,
    High,
}

impl DraftEffort {
    fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Minimal => "minimal",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

pub struct ModelDrafter {
    client: Client,
    completions: Url,
    model: String,
    effort: DraftEffort,
    authorization: Option<header::HeaderValue>,
}

pub struct ModelSetupError(String);

impl fmt::Debug for ModelSetupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}

impl fmt::Display for ModelSetupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ModelSetupError {}

impl ModelDrafter {
    pub fn new(
        endpoint: DraftEndpoint,
        model: String,
        key_file: Option<&Path>,
        effort: DraftEffort,
    ) -> Result<Self, ModelSetupError> {
        let completions = endpoint.into_url();
        if model.trim().is_empty() {
            return Err(ModelSetupError(
                "The draft model name must be nonempty.".into(),
            ));
        }
        let authorization = key_file.map(read_key).transpose()?;
        let client = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .build()
            .map_err(|_| ModelSetupError("Could not build the draft HTTP client.".into()))?;
        Ok(Self {
            client,
            completions,
            model,
            effort,
            authorization,
        })
    }

    async fn ask<T: DeserializeOwned>(&self, body: Value) -> Result<T, PortFailure> {
        let mut request = self.client.post(self.completions.clone()).json(&body);
        if let Some(authorization) = &self.authorization {
            request = request.header(header::AUTHORIZATION, authorization.clone());
        }
        let reply = request.send().await.map_err(|_| PortFailure::Unreachable)?;
        let status = reply.status();
        if status.is_redirection() {
            return Err(PortFailure::Redirected);
        }
        if !status.is_success() {
            return Err(PortFailure::Http(status.as_u16()));
        }
        let reply: Completion =
            json_object(&bounded(reply).await?).ok_or(PortFailure::WrongShape)?;
        let choice = reply.choices.first().ok_or(PortFailure::WrongShape)?;
        if choice.finish_reason != "stop" {
            return Err(PortFailure::TokenLimit);
        }
        let content = choice
            .message
            .as_ref()
            .and_then(|message| message.content.as_deref())
            .ok_or(PortFailure::WrongShape)?;
        json_object(content.as_bytes()).ok_or(PortFailure::WrongShape)
    }
}

impl Drafter for ModelDrafter {
    fn draft<'a>(
        &'a self,
        question: &'a str,
        purpose: &'a str,
        notes: &'a [DraftNote],
    ) -> DraftFuture<'a> {
        Box::pin(async {
            let DraftReply { sentences } = self
                .ask(prompt::draft(
                    &self.model,
                    self.effort.as_str(),
                    question,
                    purpose,
                    notes,
                ))
                .await?;
            Ok(DraftOutput::Model(sentences))
        })
    }
}

impl Checker for ModelDrafter {
    fn check<'a>(&'a self, removed: &'a [&'a str], sentences: &'a [&'a str]) -> CheckFuture<'a> {
        Box::pin(async {
            let CheckReply { verdicts } = self
                .ask(prompt::check(
                    &self.model,
                    self.effort.as_str(),
                    removed,
                    sentences,
                ))
                .await?;
            Ok(verdicts)
        })
    }
}

#[derive(Deserialize)]
struct Completion {
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
struct Choice {
    finish_reason: String,
    message: Option<Message>,
}

#[derive(Deserialize)]
struct Message {
    content: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CheckReply {
    verdicts: Vec<Verdict>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DraftReply {
    sentences: Vec<CitedSentence>,
}

/// A draft is at most 1000 characters. A reply far beyond that is not one, and is not read to its end.
const REPLY_LIMIT: usize = 1024 * 1024;

async fn bounded(mut reply: reqwest::Response) -> Result<Vec<u8>, PortFailure> {
    let mut body = Vec::new();
    while let Some(chunk) = reply.chunk().await.map_err(|_| PortFailure::Unreachable)? {
        if body.len() + chunk.len() > REPLY_LIMIT {
            return Err(PortFailure::WrongShape);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn read_key(path: &Path) -> Result<header::HeaderValue, ModelSetupError> {
    let invalid = || ModelSetupError(format!("Could not use draft key file {}.", path.display()));
    let raw = std::fs::read_to_string(path).map_err(|_| invalid())?;
    let key = raw.trim();
    if key.is_empty() {
        return Err(invalid());
    }
    let mut value =
        header::HeaderValue::from_str(&format!("Bearer {key}")).map_err(|_| invalid())?;
    value.set_sensitive(true);
    Ok(value)
}
