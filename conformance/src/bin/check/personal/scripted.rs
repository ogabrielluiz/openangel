use crate::error::Result;
use chrono::{DateTime, TimeDelta, Utc};
use openangel_conformance::{Finding, Outcome, PURPOSE, QUESTION, ReadQuery};
use reqwest::Url;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    Args,
    fixture::{AnswerCopy, Company, Terms},
    observe::{Mark, RequestRecord},
    personal::script::{ID, PERMISSION, REQUEST, Reply, SECRET, Script},
    process::reserve_address,
};

pub struct Fixture {
    pub company: Company,
    pub script: Script,
    _directory: TempDir,
}

impl Fixture {
    pub async fn start(
        args: &Args,
        tokens: impl IntoIterator<Item = Reply>,
        reads: impl IntoIterator<Item = Reply>,
    ) -> Result<Self> {
        let directory = tempfile::tempdir_in(&args.work_dir)?;
        let script = Script::start(tokens, reads).await?;
        let company = Company::start(
            args,
            &directory,
            reserve_address()?,
            &script.origin,
            ID,
            SECRET,
            Terms::default(),
        )
        .await?;
        Ok(Self {
            company,
            script,
            _directory: directory,
        })
    }

    pub async fn begin(&mut self) -> Result<Url> {
        let handle = self.company.browser.connect().await?;
        if handle != REQUEST {
            return Err(Finding::GoTo.into());
        }
        self.company.browser.return_url(&handle, PERMISSION)
    }

    pub async fn seed(&mut self, copy: AnswerCopy<'_>, until: DateTime<Utc>) -> Result<()> {
        let url = self.begin().await?;
        self.company
            .browser
            .returned(url, true, Outcome::Connected)
            .await?;
        self.script.reads_complete()?;
        self.expect_reads(&[ReadQuery::Request(REQUEST.into())])?;
        self.company.same_answer(copy, until).await
    }

    pub fn reads(&self) -> Vec<RequestRecord> {
        self.script.log.reads_from(Mark::START)
    }

    pub fn expect_reads(&self, queries: &[ReadQuery]) -> Result<()> {
        self.script
            .log
            .reads_since(Mark::START, PERMISSION, queries)
    }

    pub fn first_reads(&self, expected: usize) -> Result<Vec<RequestRecord>> {
        self.expect_reads(&vec![ReadQuery::Request(REQUEST.into()); expected])?;
        Ok(self.reads())
    }
}

pub fn deadline() -> DateTime<Utc> {
    openangel_conformance::now() + TimeDelta::minutes(10)
}

pub fn answer(copy: AnswerCopy<'_>, use_by: DateTime<Utc>) -> Value {
    permission(
        "active",
        None,
        json!({"text":copy.text,"version":copy.version,"useBy":use_by}),
    )
}

pub fn permission(status: &str, ask_by: Option<DateTime<Utc>>, answer: Value) -> Value {
    json!({"status":status,"question":QUESTION,"purpose":PURPOSE,"askBy":ask_by,"answer":answer})
}
