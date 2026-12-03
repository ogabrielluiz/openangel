use std::fmt;

use openangel_conformance::Finding;
use serde_json::Value;

pub type Result<T> = std::result::Result<T, StepError>;

#[derive(Debug)]
pub enum StepError {
    Company(Finding),
    Fixture(FixtureError),
}

impl fmt::Display for StepError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Company(finding) => finding.fmt(out),
            Self::Fixture(error) => error.fmt(out),
        }
    }
}

#[derive(Debug)]
pub struct FixtureError(String);

impl FixtureError {
    pub fn new(detail: impl fmt::Display) -> Self {
        Self(detail.to_string())
    }
}

impl fmt::Display for FixtureError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str(&self.0)
    }
}

impl From<FixtureError> for StepError {
    fn from(error: FixtureError) -> Self {
        Self::Fixture(error)
    }
}

impl From<Finding> for StepError {
    fn from(finding: Finding) -> Self {
        Self::Company(finding)
    }
}

macro_rules! fixture_errors {
    ($($kind:ty),+ $(,)?) => {
        $(
            impl From<$kind> for StepError {
                fn from(error: $kind) -> Self {
                    FixtureError::new(error).into()
                }
            }
        )+
    };
}

fixture_errors!(
    std::io::Error,
    reqwest::Error,
    serde_json::Error,
    chrono::ParseError,
    url::ParseError,
);

pub fn field<'a>(value: &'a Value, name: &str) -> Result<&'a str> {
    value[name]
        .as_str()
        .ok_or_else(|| FixtureError::new(format!("missing string member {name} in {value}")).into())
}
