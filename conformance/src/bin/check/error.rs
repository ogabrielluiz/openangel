use std::{fmt, io};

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
pub enum AgentRole {
    Personal,
    Company,
}

#[derive(Debug)]
pub enum FixtureError {
    Operation(String),
    Spawn {
        role: AgentRole,
        kind: io::ErrorKind,
    },
}

impl FixtureError {
    pub fn new(detail: impl fmt::Display) -> Self {
        Self::Operation(detail.to_string())
    }
}

impl fmt::Display for FixtureError {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Operation(detail) => out.write_str(detail),
            Self::Spawn { role, kind } => {
                let role = match role {
                    AgentRole::Personal => "personal agent",
                    AgentRole::Company => "company agent",
                };
                write!(out, "could not start the {role} ({kind})")
            }
        }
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
