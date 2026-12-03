mod browser;

use std::{ffi::OsString, fs, path::PathBuf, process::Command, time::Duration};

use crate::error::{FixtureError, Result};
use chrono::{DateTime, Utc};
use openangel_conformance::{
    ACCOUNT, AttemptState, CONNECT_PATH, CompanyRoute, Finding, HeldState, Outcome, identifier,
    utc_time,
};
use reqwest::{Client, Response, Url, header};
use serde_json::Value;
use std::net::SocketAddr;
use tempfile::TempDir;

use super::{
    Args,
    process::{Process, free_address},
};

pub use openangel_conformance::{FIRST, SECOND, THIRD};

#[derive(Clone, Copy)]
pub struct AnswerCopy<'a> {
    pub text: &'a str,
    pub version: u64,
}

pub const V1: AnswerCopy<'static> = AnswerCopy {
    text: FIRST,
    version: 1,
};
pub const V2: AnswerCopy<'static> = AnswerCopy {
    text: SECOND,
    version: 2,
};
pub const V3: AnswerCopy<'static> = AnswerCopy {
    text: THIRD,
    version: 3,
};

pub fn http() -> Result<Client> {
    Ok(Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(15))
        .build()?)
}

pub use browser::Browser;

pub struct Company {
    pub browser: Browser,
    process: Option<Process>,
    command: Vec<OsString>,
    listen: String,
    origin: String,
    id: String,
    secret: String,
    terms: Terms,
    file: PathBuf,
    http: Client,
}

impl Company {
    pub fn new(
        args: &Args,
        directory: &TempDir,
        listen: SocketAddr,
        origin: &str,
        id: &str,
        secret: &str,
        terms: Terms,
    ) -> Result<Self> {
        let state_dir = directory.path().canonicalize()?.join("company");
        fs::create_dir(&state_dir)?;
        let http = http()?;
        let browser = Browser::new(http.clone(), listen, origin);
        Ok(Self {
            browser,
            process: None,
            command: args.command.clone(),
            listen: listen.to_string(),
            origin: origin.to_owned(),
            id: id.to_owned(),
            secret: secret.to_owned(),
            terms,
            file: state_dir.join("state"),
            http,
        })
    }

    pub async fn start(
        args: &Args,
        directory: &TempDir,
        origin: &str,
        id: &str,
        secret: &str,
        terms: Terms,
    ) -> Result<Self> {
        let mut company = Self::new(args, directory, free_address()?, origin, id, secret, terms)?;
        company.launch().await?;
        Ok(company)
    }

    pub async fn launch(&mut self) -> Result<()> {
        let mut command = Command::new(&self.command[0]);
        command
            .args(&self.command[1..])
            .envs([
                ("OA_PERSONAL_AGENT_URL", self.origin.as_str()),
                ("OA_CLIENT_ID", &self.id),
                ("OA_CLIENT_SECRET", &self.secret),
                ("OA_ACCOUNT", ACCOUNT),
                ("OA_LISTEN_ADDR", &self.listen),
            ])
            .env_remove("OA_PERMISSION_ID")
            .env("OA_LASTS_SECONDS", self.terms.lasts.to_string())
            .env("OA_STOP_WITHIN_SECONDS", self.terms.stop.to_string())
            .env("OA_STATE_PATH", &self.file);
        let mut process = Process::start(command)?;
        process
            .ready(&self.http, &self.url("personalization"), 200)
            .await
            .map_err(|error| Finding::Ready(error.to_string()))?;
        self.process = Some(process);
        Ok(())
    }

    pub async fn stop(&mut self) -> Result<()> {
        self.process
            .take()
            .ok_or_else(|| FixtureError::new("company agent already stopped"))?
            .stop()
            .await
            .map_err(|error| Finding::Shutdown(error.to_string()).into())
    }

    pub fn kill(&mut self) -> Result<()> {
        self.process
            .take()
            .ok_or_else(|| FixtureError::new("company agent already stopped"))?
            .kill()
    }

    pub async fn crash_restart(&mut self) -> Result<()> {
        self.kill()?;
        self.launch().await
    }

    pub async fn restart(&mut self) -> Result<()> {
        self.stop().await?;
        self.launch().await
    }

    pub fn url(&self, route: &str) -> String {
        format!("http://{}/{route}", self.listen)
    }

    pub async fn attempt(&self, expected: AttemptState) -> Result<()> {
        let state = self.personalization().await?;
        let actual = member(&state, "attempt")?;
        if actual != expected {
            return Err(Finding::attempt(expected, actual).into());
        }
        Ok(())
    }

    pub async fn sync_response(&self) -> Result<Value> {
        company_json(
            self.http
                .post(self.url("sync"))
                .send()
                .await
                .map_err(company_call)?,
        )
        .await
    }

    pub async fn sync(&self, expected: Outcome) -> Result<()> {
        check_sync(&self.sync_response().await?, expected)
    }

    pub async fn personalization(&self) -> Result<Value> {
        company_json(
            self.http
                .get(self.url("personalization"))
                .send()
                .await
                .map_err(company_call)?,
        )
        .await
    }

    pub async fn active(
        &self,
        AnswerCopy { text, version }: AnswerCopy<'_>,
    ) -> Result<DateTime<Utc>> {
        let state = self.personalization().await?;
        check_state(&state, HeldState::Active)?;
        let actual = openangel_conformance::version_number(&state["version"])
            .ok_or_else(|| Finding::InvalidMember("version".into()))?;
        if actual != version {
            return Err(Finding::Version {
                expected: version,
                actual,
            }
            .into());
        }
        if state["paragraph"] != text {
            return Err(Finding::Paragraph.into());
        }
        let use_by = state["useBy"].as_str().ok_or(Finding::InvalidUseBy)?;
        let use_by = utc_time(use_by).map_err(|_| Finding::InvalidUseBy)?;
        self.text_present(text)?;
        Ok(use_by)
    }

    pub async fn same_answer(&self, copy: AnswerCopy<'_>, deadline: DateTime<Utc>) -> Result<()> {
        let observed = self.active(copy).await?;
        if observed != deadline {
            return Err(Finding::ChangedUseBy {
                expected: deadline,
                actual: observed,
            }
            .into());
        }
        Ok(())
    }

    pub async fn empty(&self, expected: HeldState) -> Result<()> {
        let state = self.personalization().await?;
        check_state(&state, expected)?;
        if ["paragraph", "version", "useBy"]
            .iter()
            .all(|key| state.get(key) == Some(&Value::Null))
        {
            Ok(())
        } else {
            Err(Finding::NonNullAnswer.into())
        }
    }

    pub fn text_present(&self, text: &str) -> Result<()> {
        match fs::read_to_string(&self.file) {
            Ok(contents) if contents.contains(text) => Ok(()),
            Ok(_) => Err(Finding::FileMissingText.into()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Err(Finding::FileMissingText.into())
            }
            Err(error) if error.kind() == std::io::ErrorKind::InvalidData => {
                Err(Finding::InvalidStateEncoding.into())
            }
            Err(error) => Err(error.into()),
        }
    }

    pub fn text_removed(&self, texts: &[&str]) -> Result<()> {
        for entry in fs::read_dir(
            self.file
                .parent()
                .ok_or_else(|| FixtureError::new("missing state directory"))?,
        )? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let contents = match fs::read(entry.path()) {
                Ok(contents) => contents,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => return Err(error.into()),
            };
            if entry.path() == self.file && std::str::from_utf8(&contents).is_err() {
                return Err(Finding::InvalidStateEncoding.into());
            }
            for text in texts {
                if contents
                    .windows(text.len())
                    .any(|chunk| chunk == text.as_bytes())
                {
                    return Err(Finding::FileHolds((*text).into()).into());
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
pub struct Terms {
    pub lasts: i64,
    pub stop: i64,
}

impl Default for Terms {
    fn default() -> Self {
        Self {
            lasts: 1800,
            stop: 900,
        }
    }
}

fn usable_cookie(cookie: &str) -> bool {
    let mut parts = cookie.split(';').map(str::trim);
    let valid_pair = parts
        .next()
        .and_then(|part| part.split_once('='))
        .is_some_and(|(name, value)| !name.is_empty() && !value.is_empty());
    let mut root = false;
    for part in parts {
        let (name, value) = part.split_once('=').unwrap_or((part, ""));
        let name = name.trim();
        let value = value.trim();
        if name.eq_ignore_ascii_case("secure")
            || (name.eq_ignore_ascii_case("samesite") && value.eq_ignore_ascii_case("strict"))
        {
            return false;
        }
        root |= name.eq_ignore_ascii_case("path") && value == "/";
    }
    valid_pair && root
}

fn member<T: serde::de::DeserializeOwned>(body: &Value, name: &str) -> Result<T> {
    serde_json::from_value(body[name].clone())
        .map_err(|_| Finding::InvalidMember(name.into()).into())
}

pub fn check_outcome(body: &Value, route: CompanyRoute, expected: Outcome) -> Result<()> {
    let actual = member(body, "outcome")?;
    if actual != expected {
        return Err(Finding::outcome(route, expected, actual).into());
    }
    Ok(())
}

fn check_state(state: &Value, expected: HeldState) -> Result<()> {
    let actual = member(state, "state")?;
    if actual != expected {
        return Err(Finding::state(expected, actual).into());
    }
    Ok(())
}

pub fn check_sync(state: &Value, expected: Outcome) -> Result<()> {
    let actual = member(state, "outcome")?;
    if actual != expected {
        return Err(Finding::sync(expected, actual).into());
    }
    Ok(())
}

async fn company_json(response: Response) -> Result<Value> {
    if response.status() != 200 {
        return Err(Finding::HttpStatus(response.status().as_u16()).into());
    }
    let body = response.bytes().await.map_err(company_call)?;
    let value: Value = serde_json::from_slice(&body).map_err(|_| Finding::InvalidResponse)?;
    if !value.is_object() {
        return Err(Finding::InvalidResponse.into());
    }
    Ok(value)
}

fn company_call(error: reqwest::Error) -> Finding {
    Finding::CompanyCall(error.to_string())
}

pub async fn expect_json(response: Response, expected: u16) -> Result<Value> {
    let status = response.status();
    let body = response.bytes().await?;
    if status != expected {
        return Err(FixtureError::new(format!(
            "HTTP {status} with body {}",
            String::from_utf8_lossy(&body)
        ))
        .into());
    }
    if status == 204 && body.is_empty() {
        return Ok(Value::Null);
    }
    Ok(serde_json::from_slice(&body)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_sync_reply_may_hold_members_the_check_does_not_name() {
        let reply = json!({"outcome": "unreachable", "reason": "status 500"});
        assert!(check_sync(&reply, Outcome::Unreachable).is_ok());
        assert!(check_sync(&reply, Outcome::Updated).is_err());
    }
}
