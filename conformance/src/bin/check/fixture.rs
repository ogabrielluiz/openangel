mod browser;
#[cfg(test)]
mod interruptions;
mod recovery;

use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

const STATE_FILE: &str = "state";

use crate::error::{AgentRole, FixtureError, Result};
use axum::body::Bytes;
use chrono::{DateTime, Utc};
use openangel_conformance::{
    ACCOUNT, AttemptState, CONNECT_PATH, CompanyRoute, Finding, HeldState, Outcome, identifier,
    utc_time,
};
use reqwest::{Client, Response, Url, header};
use serde_json::Value;
use std::net::{SocketAddr, TcpListener};
use tempfile::TempDir;

use super::{Args, process::Process};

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
    binary_state: bool,
    recovery: Option<RecoveryFiles>,
    http: Client,
}

impl Company {
    fn new(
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
        let recovery = args
            .check_restores
            .then(|| RecoveryFiles::new(&state_dir))
            .transpose()?;
        Ok(Self {
            browser,
            process: None,
            command: args.command.clone(),
            listen: listen.to_string(),
            origin: origin.to_owned(),
            id: id.to_owned(),
            secret: secret.to_owned(),
            terms,
            file: state_dir.join(STATE_FILE),
            binary_state: args.binary_state,
            recovery,
            http,
        })
    }

    pub async fn start(
        args: &Args,
        directory: &TempDir,
        reservation: TcpListener,
        origin: &str,
        id: &str,
        secret: &str,
        terms: Terms,
    ) -> Result<Self> {
        let listen = reservation.local_addr()?;
        let mut company = Self::new(args, directory, listen, origin, id, secret, terms)?;
        drop(reservation);
        company.launch().await?;
        Ok(company)
    }

    pub async fn launch(&mut self) -> Result<()> {
        let mut process = self.spawn()?;
        process
            .ready(&self.http, &self.url("personalization"), 200)
            .await
            .map_err(|error| Finding::Ready(error.to_string()))?;
        self.process = Some(process);
        Ok(())
    }

    pub async fn launch_recovery(&mut self, deleted: &[&str]) -> Result<Value> {
        let mut process = self.spawn()?;
        process
            .listening(&self.listen)
            .await
            .map_err(|error| Finding::Ready(error.to_string()))?;
        self.recovery()?.inspect(deleted)?;
        let body = company_body(self.personalization_response().await?).await?;
        let first = parse_company_json(&body)?;
        if !deleted.is_empty() {
            let location = "the first personalization response";
            recovery::reject_copies(&body, deleted, location)?;
            recovery::reject_copies(first.to_string().as_bytes(), deleted, location)?;
        }
        self.process = Some(process);
        Ok(first)
    }

    fn spawn(&self) -> Result<Process> {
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
            .env_remove("OA_FACTS_PATH")
            .env("OA_LASTS_SECONDS", self.terms.lasts.to_string())
            .env("OA_STOP_WITHIN_SECONDS", self.terms.stop.to_string())
            .env("OA_STATE_PATH", &self.file);
        if let Some(recovery) = &self.recovery {
            recovery.spawn(command)
        } else {
            Process::start(command, AgentRole::Company)
        }
    }

    pub fn recovery(&self) -> Result<&RecoveryFiles> {
        self.recovery
            .as_ref()
            .ok_or_else(|| FixtureError::new("recovery storage was not configured").into())
    }

    pub fn install_backup(&self, backup: &[u8]) -> Result<()> {
        if self.process.is_some() {
            return Err(
                FixtureError::new("cannot restore while the company agent is running").into(),
            );
        }
        self.recovery()?.install(backup)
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
        company_json(self.personalization_response().await?).await
    }

    async fn personalization_response(&self) -> Result<Response> {
        Ok(self
            .http
            .get(self.url("personalization"))
            .send()
            .await
            .map_err(company_call)?)
    }

    pub async fn active(&self, copy: AnswerCopy<'_>) -> Result<DateTime<Utc>> {
        self.active_state(&self.personalization().await?, copy)
    }

    pub fn active_state(
        &self,
        state: &Value,
        AnswerCopy { text, version }: AnswerCopy<'_>,
    ) -> Result<DateTime<Utc>> {
        check_state(state, HeldState::Active)?;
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
        self.same_answer_state(&self.personalization().await?, copy, deadline)
    }

    pub fn same_answer_state(
        &self,
        state: &Value,
        copy: AnswerCopy<'_>,
        deadline: DateTime<Utc>,
    ) -> Result<()> {
        let observed = self.active_state(state, copy)?;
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
        check_empty(&self.personalization().await?, expected)
    }

    fn read_state(&self, path: &Path) -> Result<Option<Vec<u8>>> {
        let contents = if self.recovery.is_some() {
            let Some(contents) = recovery::regular_file(path, "the state file")? else {
                return Ok(None);
            };
            contents
        } else {
            match fs::read(path) {
                Ok(contents) => contents,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(error) => return Err(error.into()),
            }
        };
        if !self.binary_state && path == self.file && std::str::from_utf8(&contents).is_err() {
            return Err(Finding::InvalidStateEncoding.into());
        }
        Ok(Some(contents))
    }

    pub fn text_present(&self, text: &str) -> Result<()> {
        if self
            .read_state(&self.file)?
            .is_some_and(|bytes| contains_text(&bytes, text))
        {
            Ok(())
        } else {
            Err(Finding::FileMissingText.into())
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
            let Some(contents) = self.read_state(&entry.path())? else {
                continue;
            };
            for text in texts {
                if contains_text(&contents, text) {
                    return Err(Finding::FileHolds((*text).into()).into());
                }
            }
        }
        Ok(())
    }
}

pub use recovery::{ANSWERS, RecoveryFiles};

fn contains_text(contents: &[u8], text: &str) -> bool {
    text.is_empty()
        || contents
            .windows(text.len())
            .any(|chunk| chunk == text.as_bytes())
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

pub fn check_empty(state: &Value, expected: HeldState) -> Result<()> {
    check_state(state, expected)?;
    if ["paragraph", "version", "useBy"]
        .iter()
        .all(|key| state.get(key) == Some(&Value::Null))
    {
        Ok(())
    } else {
        Err(Finding::NonNullAnswer.into())
    }
}

pub fn check_sync(state: &Value, expected: Outcome) -> Result<()> {
    let actual = member(state, "outcome")?;
    if actual != expected {
        return Err(Finding::sync(expected, actual).into());
    }
    Ok(())
}

async fn company_json(response: Response) -> Result<Value> {
    parse_company_json(&company_body(response).await?)
}

async fn company_body(response: Response) -> Result<Bytes> {
    if response.status() != 200 {
        return Err(Finding::HttpStatus(response.status().as_u16()).into());
    }
    Ok(response.bytes().await.map_err(company_call)?)
}

fn parse_company_json(body: &[u8]) -> Result<Value> {
    let value: Value = serde_json::from_slice(body).map_err(|_| Finding::InvalidResponse)?;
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
    use crate::error::StepError;
    use clap::Parser;
    use serde_json::json;

    fn fixture(flags: &[&str]) -> (TempDir, Company) {
        let args = Args::try_parse_from(
            ["check"]
                .into_iter()
                .chain(flags.iter().copied())
                .chain(["--", "company"]),
        )
        .unwrap();
        let directory = TempDir::new().unwrap();
        let company = Company::new(
            &args,
            &directory,
            "127.0.0.1:8000".parse().unwrap(),
            "http://127.0.0.1:8001",
            "company",
            "secret",
            Terms::default(),
        )
        .unwrap();
        (directory, company)
    }

    #[tokio::test]
    async fn the_default_state_file_must_still_be_utf8() {
        let (_dir, company) = fixture(&[]);
        fs::write(&company.file, b"\xffanswer").unwrap();
        for result in [
            company.text_present("answer"),
            company.text_removed(&["old"]),
        ] {
            assert!(matches!(
                result,
                Err(StepError::Company(Finding::InvalidStateEncoding))
            ));
        }
    }

    #[tokio::test]
    async fn binary_state_requires_the_exact_answer_bytes_in_the_main_file() {
        let (_dir, company) = fixture(&["--binary-state"]);
        let answer = "café";
        fs::write(&company.file, b"\xff\0caf\xc3\xa9\0\x80").unwrap();
        company.text_present(answer).unwrap();
        assert!(matches!(
            company.text_removed(&[answer]),
            Err(StepError::Company(Finding::FileHolds(_)))
        ));
        fs::write(&company.file, b"\xff\0caf\xe9").unwrap();
        assert!(matches!(
            company.text_present(answer),
            Err(StepError::Company(Finding::FileMissingText))
        ));
        company.text_removed(&[answer]).unwrap();
    }

    #[tokio::test]
    async fn a_journal_cannot_supply_a_missing_answer_or_keep_a_deleted_one() {
        for flags in [&[][..], &["--binary-state"][..]] {
            let (_dir, company) = fixture(flags);
            fs::write(&company.file, "current").unwrap();
            let journal = company.file.with_extension("journal");
            fs::write(&journal, b"\0\xffprevious").unwrap();
            assert!(matches!(
                company.text_present("previous"),
                Err(StepError::Company(Finding::FileMissingText))
            ));
            assert!(matches!(
                company.text_removed(&["older", "previous"]),
                Err(StepError::Company(Finding::FileHolds(_)))
            ));
            fs::write(journal, b"\xff").unwrap();
            company.text_removed(&["previous"]).unwrap();
        }
    }

    #[test]
    fn a_sync_reply_may_hold_members_the_check_does_not_name() {
        let reply = json!({"outcome": "unreachable", "reason": "status 500"});
        assert!(check_sync(&reply, Outcome::Unreachable).is_ok());
        assert!(check_sync(&reply, Outcome::Updated).is_err());
    }
}
