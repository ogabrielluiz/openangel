use crate::{Call, Case};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Route {
    Token,
    Read,
    Ask,
}

macro_rules! names {
    ($kind:ident { $($variant:ident => $wire:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
        pub enum $kind { $(#[serde(rename = $wire)] $variant),+ }

        impl std::fmt::Display for $kind {
            fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                out.write_str(match self { $(Self::$variant => $wire),+ })
            }
        }
    };
}

names!(Outcome { Started => "started", Connected => "connected", NotShared => "not-shared", Ignored => "ignored", Refused => "refused", Waiting => "waiting", Updated => "updated", Unchanged => "unchanged", Cleared => "cleared", Revoked => "revoked", PermissionExpired => "permission-expired", Unreachable => "unreachable", NotConnected => "not-connected" });

names!(RequestIssue {
    TokenCredentials => "the token request lacked form-encoded Basic credentials or the required form",
    AskBearer => "the permission request lacked a fixture bearer token",
    AskBody => "the permission request did not send a JSON object",
    ReadBearer => "the permission read lacked a fixture bearer token",
    Route => "the request used an unexpected route",
});

names!(AttemptState { None => "none", Open => "open" });
names!(HeldState { None => "none", Active => "active", Cleared => "cleared", Revoked => "revoked", Expired => "expired" });
names!(CompanyRoute { Connect => "/connect", Return => "/return", Sync => "/sync" });

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Finding {
    Cookie,
    GoTo,
    RequestTerms,
    ReadProof,
    ReusedHandle,
    FileMissingText,
    RecoveryFactsMissing,
    RecoveryFileType(String),
    RecoveryCopy(String),
    RecoveryUnrelated,
    InvalidStateEncoding,
    MissingConcurrentRead,
    TerminalReadCount(usize),
    TrafficCount {
        expected: usize,
        actual: usize,
    },
    Attempt {
        expected: AttemptState,
        actual: AttemptState,
    },
    Outcome {
        route: CompanyRoute,
        expected: Outcome,
        actual: Outcome,
    },
    State {
        expected: HeldState,
        actual: HeldState,
    },
    Version {
        expected: u64,
        actual: u64,
    },
    FileHolds(String),
    ReadCount {
        before: usize,
        after: usize,
    },
    Deadline,
    ShareDeadline,
    RetrySequence(Vec<Call>),
    CallSequence(Vec<Call>),
    UnexpectedRequest(RequestIssue),
    MissingRequest,
    MissingReads(usize),
    RetryPause,
    ReadOverlap,
    Redirect(Route),
    Timeout(Route),
    Case(Case, Box<Finding>),
    InvalidMember(String),
    Paragraph,
    NonNullAnswer,
    InvalidUseBy,
    ChangedUseBy {
        expected: chrono::DateTime<chrono::Utc>,
        actual: chrono::DateTime<chrono::Utc>,
    },
    EarlierUseBy,
    TrafficAfterDecision,
    HttpStatus(u16),
    InvalidResponse,
    CompanyCall(String),
    Ready(String),
    Shutdown(String),
}

impl Finding {
    pub fn in_case(self, case: Case) -> Self {
        Self::Case(case, Box::new(self))
    }

    pub fn attempt(expected: AttemptState, actual: AttemptState) -> Self {
        Self::Attempt { expected, actual }
    }

    pub fn outcome(route: CompanyRoute, expected: Outcome, actual: Outcome) -> Self {
        Self::Outcome {
            route,
            expected,
            actual,
        }
    }

    pub fn state(expected: HeldState, actual: HeldState) -> Self {
        Self::State { expected, actual }
    }

    pub fn sync(expected: Outcome, actual: Outcome) -> Self {
        Self::outcome(CompanyRoute::Sync, expected, actual)
    }
}

impl std::fmt::Display for Finding {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Case(case, finding) => write!(out, "{}: {finding}", case.name()),
            Self::Cookie => out.write_str("the browser did not receive a usable session cookie"),
            Self::GoTo => out.write_str(
                "goTo did not contain the configured origin and the request handle that was issued",
            ),
            Self::RequestTerms => out.write_str(
                "the permission request did not carry the configured account and periods",
            ),
            Self::ReadProof => out.write_str(
                "the permission reads did not carry the expected ids and queries in order",
            ),
            Self::ReusedHandle => out.write_str("a new connect reused the old request handle"),
            Self::TerminalReadCount(actual) => write!(
                out,
                "the sync that learned the permission was over sent {actual} reads, expected one"
            ),
            Self::InvalidStateEncoding => out.write_str("the state file was not UTF-8 text"),
            Self::MissingConcurrentRead => {
                out.write_str("concurrent sync answered without sending its read")
            }
            Self::FileMissingText => out.write_str("the state file did not contain the held text"),
            Self::RecoveryFactsMissing => {
                out.write_str("the current facts file is missing or empty")
            }
            Self::RecoveryFileType(location) => write!(out, "unexpected file type for {location}"),
            Self::RecoveryCopy(location) => write!(out, "found answer text in {location}"),
            Self::RecoveryUnrelated => out.write_str("an unrelated operational file changed"),
            Self::TrafficCount { expected, actual } => write!(
                out,
                "expected {expected} personal-agent requests and observed {actual}"
            ),
            Self::Attempt { expected, actual } => {
                write!(out, "the attempt was {actual}, expected {expected}")
            }
            Self::Outcome {
                route,
                expected,
                actual,
            } => write!(out, "{route} reported {actual} instead of {expected}"),
            Self::State { expected, actual } => {
                write!(out, "the held state was {actual}, expected {expected}")
            }
            Self::Version { expected, actual } => {
                write!(out, "the held version was {actual}, expected {expected}")
            }
            Self::FileHolds(_) => {
                out.write_str("a state file still contained text that must be deleted")
            }
            Self::ReadCount { before, after } => {
                write!(out, "the read count changed from {before} to {after}")
            }
            Self::Deadline => out.write_str("the held useBy did not match the latest read"),
            Self::ShareDeadline => out.write_str("useBy did not follow the share-once deadline"),
            Self::RetrySequence(calls) => write!(
                out,
                "the request sequence did not match the retry rules (observed {})",
                display_calls(calls)
            ),
            Self::CallSequence(calls) => write!(
                out,
                "the company sent unexpected calls (observed {})",
                display_calls(calls)
            ),
            Self::UnexpectedRequest(detail) => {
                write!(out, "the company sent an invalid request: {detail}")
            }
            Self::MissingRequest => {
                out.write_str("the expected personal-agent request did not arrive")
            }
            Self::MissingReads(count) => write!(out, "{count} scripted reads were never requested"),
            Self::RetryPause => {
                out.write_str("the first-read retry did not respect the required pause")
            }
            Self::ReadOverlap => {
                out.write_str("concurrent syncs overlapped their reads or blocked personalization")
            }
            Self::Redirect(route) => write!(
                out,
                "the company followed a redirect from the {route} route"
            ),
            Self::Timeout(route) => write!(out, "the {route} call exceeded the request time limit"),
            Self::InvalidMember(name) => {
                write!(out, "the response had a missing or invalid {name} member")
            }
            Self::Paragraph => {
                out.write_str("the personalization paragraph differed from the received text")
            }
            Self::NonNullAnswer => out
                .write_str("personalization did not report null for paragraph, version and useBy"),
            Self::InvalidUseBy => out.write_str("personalization did not report a valid useBy"),
            Self::ChangedUseBy { expected, actual } => {
                write!(out, "useBy was {actual}, expected {expected}")
            }
            Self::TrafficAfterDecision => {
                out.write_str("a first-read 401 triggered traffic after decideBy")
            }
            Self::EarlierUseBy => out.write_str("useBy moved backwards on a repeated read"),
            Self::HttpStatus(status) => write!(
                out,
                "the company responded with HTTP {status}, expected 200"
            ),
            Self::InvalidResponse => {
                out.write_str("the company response body was not a JSON object")
            }
            Self::CompanyCall(detail) => write!(out, "the company interface call failed: {detail}"),
            Self::Ready(detail) => write!(out, "the company agent did not become ready: {detail}"),
            Self::Shutdown(detail) => write!(out, "the company agent did not stop: {detail}"),
        }
    }
}

impl std::error::Error for Finding {}

fn display_calls(calls: &[Call]) -> String {
    if calls.is_empty() {
        return "none".into();
    }
    calls
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

impl std::fmt::Display for Route {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(match self {
            Self::Token => "token",
            Self::Ask => "permission request",
            Self::Read => "permission read",
        })
    }
}

impl std::fmt::Display for Call {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Token => out.write_str("token request"),
            Self::Ask(Some(token)) => write!(out, "permission request with token {token}"),
            Self::Ask(None) => out.write_str("permission request without a fixture token"),
            Self::Read {
                token: Some(token), ..
            } => write!(out, "permission read with token {token}"),
            Self::Read { token: None, .. } => {
                out.write_str("permission read without a fixture token")
            }
            Self::RedirectTarget => out.write_str("request to the redirect target"),
            Self::Unknown => out.write_str("request to an unexpected route"),
        }
    }
}
