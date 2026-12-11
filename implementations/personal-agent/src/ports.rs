use std::{future::Future, pin::Pin};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use serde::Deserialize;

mod clock;
pub use clock::OffsetClock;

pub struct DraftNote {
    pub number: i64,
    pub text: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CitedSentence {
    pub text: String,
    pub notes: Vec<i64>,
}

#[derive(Debug)]
pub enum DraftOutput {
    Model(Vec<CitedSentence>),
    File(Vec<String>),
}

pub trait Clock: Send + Sync {
    fn now(&self) -> DateTime<Utc>;

    fn wait_until(&self, due: DateTime<Utc>) -> Pin<Box<dyn Future<Output = ()> + Send + '_>>;
}

pub trait IdSource: Send + Sync {
    fn opaque(&self) -> String;
}

pub struct SystemClock;
pub struct RandomIds;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }

    fn wait_until(&self, due: DateTime<Utc>) -> Pin<Box<dyn Future<Output = ()> + Send + '_>> {
        Box::pin(async move {
            if let Ok(delay) = (due - self.now()).to_std() {
                tokio::time::sleep(delay).await;
            }
        })
    }
}

impl IdSource for RandomIds {
    fn opaque(&self) -> String {
        URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>())
    }
}

pub type DraftFuture<'a> =
    Pin<Box<dyn Future<Output = Result<DraftOutput, PortFailure>> + Send + 'a>>;

pub type CheckFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Vec<Verdict>, PortFailure>> + Send + 'a>>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Verdict {
    pub sentence: i64,
    pub tells: bool,
}

pub trait Checker: Send + Sync {
    fn check<'a>(&'a self, removed: &'a [&'a str], sentences: &'a [&'a str]) -> CheckFuture<'a>;
}

pub trait Drafter: Send + Sync {
    fn draft<'a>(
        &'a self,
        question: &'a str,
        purpose: &'a str,
        notes: &'a [DraftNote],
    ) -> DraftFuture<'a>;
}

#[derive(Debug)]
pub enum PortFailure {
    Http(u16),
    Unreachable,
    Redirected,
    WrongShape,
    TokenLimit,
}

pub type DraftFailure = PortFailure;

impl std::fmt::Display for PortFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Http(status) => return write!(f, "HTTP {status}"),
            Self::Unreachable => "unreachable",
            Self::Redirected => "redirected",
            Self::WrongShape => "not the asked shape",
            Self::TokenLimit => "ran out of tokens",
        })
    }
}

#[derive(Default)]
pub struct FixedDrafter(Vec<String>);

impl FixedDrafter {
    pub fn from_file(path: &std::path::Path) -> std::io::Result<Self> {
        let text = std::fs::read_to_string(path)?;
        Ok(Self(text.lines().map(str::to_owned).collect()))
    }
}

impl Drafter for FixedDrafter {
    fn draft(&self, _: &str, _: &str, _: &[DraftNote]) -> DraftFuture<'_> {
        Box::pin(async { Ok(DraftOutput::File(self.0.clone())) })
    }
}
