use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use crate::fixture::Company;
use chrono::{DateTime, TimeDelta, Utc};
use tokio::time::sleep;

use crate::error::{FixtureError, Result};
use axum::http::Uri;
use openangel_conformance::{
    Call, FIRST, Finding, HeldState, PERMISSION_PATH, REQUEST_LIMIT, ReadQuery, RequestIssue,
    Route, TIMING_SLACK, TOKEN_PATH,
};
use reqwest::{Method, header::HeaderMap};

#[derive(Clone)]
pub struct RequestRecord {
    pub at: Instant,
    pub call: Call,
    pub answered_at: Option<Instant>,
    pub issue: Option<RequestIssue>,
}

pub const REDIRECT_PATH: &str = "/redirected";

impl RequestRecord {
    pub fn new(method: &Method, uri: &Uri, headers: &HeaderMap) -> Self {
        let token = headers
            .get("authorization")
            .and_then(|h| h.to_str().ok())
            .and_then(|s| s.split_once(' '))
            .and_then(|(_, value)| value.trim_start().strip_prefix("oa_script_"))
            .and_then(|suffix| suffix.parse().ok());
        let call = match (method, uri.path(), uri.query()) {
            (_, REDIRECT_PATH, _) => Call::RedirectTarget,
            (&Method::POST, TOKEN_PATH, None) => Call::Token,
            (&Method::POST, PERMISSION_PATH, None) => Call::Ask(token),
            (&Method::GET, path, query) if path.starts_with("/openangel/permissions/") => {
                let permission = path[PERMISSION_PATH.len() + 1..].to_owned();
                Call::Read {
                    token,
                    permission,
                    query: read_query(query),
                }
            }
            _ => Call::Unknown,
        };
        Self {
            at: Instant::now(),
            call,
            answered_at: None,
            issue: None,
        }
    }
}

fn read_query(query: Option<&str>) -> ReadQuery {
    let Some(query) = query else {
        return ReadQuery::Invalid;
    };
    let mut pairs = url::form_urlencoded::parse(query.as_bytes());
    match (pairs.next(), pairs.next()) {
        (Some((key, value)), None) if key == "request" => ReadQuery::Request(value.into()),
        (Some((key, value)), None) if key == "received" => value
            .parse()
            .ok()
            .map_or(ReadQuery::Invalid, ReadQuery::Received),
        _ => ReadQuery::Invalid,
    }
}

#[derive(Clone, Copy)]
pub struct Mark(usize);

impl Mark {
    pub const START: Self = Self(0);
}

#[derive(Clone, Default)]
pub struct Log(Arc<Mutex<Vec<RequestRecord>>>);

impl Log {
    pub fn record(&self, record: RequestRecord) -> usize {
        let mut wire = self.0.lock().unwrap();
        let index = wire.len();
        wire.push(record);
        index
    }

    pub fn answered(&self, index: usize) {
        self.0.lock().unwrap()[index].answered_at = Some(Instant::now());
    }

    pub fn issue(&self, index: usize, issue: RequestIssue) {
        self.0.lock().unwrap()[index].issue = Some(issue);
    }

    pub fn mark(&self) -> Mark {
        Mark(self.0.lock().unwrap().len())
    }

    pub fn records_since(&self, mark: Mark) -> Vec<RequestRecord> {
        self.0.lock().unwrap()[mark.0..].to_vec()
    }

    pub fn reads_from(&self, mark: Mark) -> Vec<RequestRecord> {
        reads(&self.0.lock().unwrap()[mark.0..]).cloned().collect()
    }

    pub fn no_reads_since(&self, mark: Mark) -> Result<()> {
        let wire = self.0.lock().unwrap();
        let extra = reads(&wire[mark.0..]).count();
        if extra != 0 {
            let before = reads(&wire[..mark.0]).count();
            return Err(Finding::ReadCount {
                before,
                after: before + extra,
            }
            .into());
        }
        Ok(())
    }

    pub fn issues(&self) -> Result<()> {
        if let Some(issue) = self
            .0
            .lock()
            .unwrap()
            .iter()
            .find_map(|record| record.issue)
        {
            return Err(Finding::UnexpectedRequest(issue).into());
        }
        Ok(())
    }

    fn calls(&self) -> Result<Vec<Call>> {
        self.issues()?;
        Ok(self
            .0
            .lock()
            .unwrap()
            .iter()
            .map(|record| record.call.clone())
            .collect())
    }

    pub fn expect_calls(
        &self,
        expected: &[Call],
        mismatch: fn(Vec<Call>) -> Finding,
    ) -> Result<()> {
        let calls = self.calls()?;
        if calls != expected {
            return Err(mismatch(calls).into());
        }
        Ok(())
    }

    pub fn no_redirect(&self, route: Route) -> Result<()> {
        if self
            .0
            .lock()
            .unwrap()
            .iter()
            .any(|record| record.call == Call::RedirectTarget)
        {
            return Err(Finding::Redirect(route).into());
        }
        Ok(())
    }

    pub fn within_limit(&self, since: Mark, route: Route, completed: Instant) -> Result<()> {
        let wire = self.0.lock().unwrap();
        let traffic = &wire[since.0..];
        let request = traffic
            .iter()
            .find(|record| {
                matches!(
                    (route, &record.call),
                    (Route::Token, Call::Token)
                        | (Route::Ask, Call::Ask(_))
                        | (Route::Read, Call::Read { .. })
                )
            })
            .ok_or(Finding::MissingRequest)?;
        if completed.saturating_duration_since(request.at) > REQUEST_LIMIT + TIMING_SLACK {
            return Err(Finding::Timeout(route).into());
        }
        Ok(())
    }

    pub fn quiet_since(&self, Mark(expected): Mark) -> Result<()> {
        let actual = self.0.lock().unwrap().len();
        if actual != expected {
            return Err(Finding::TrafficCount { expected, actual }.into());
        }
        Ok(())
    }

    pub fn terminal_read_since(&self, mark: Mark) -> Result<()> {
        let count = self.reads_from(mark).len();
        if count != 1 {
            return Err(Finding::TerminalReadCount(count).into());
        }
        Ok(())
    }

    pub fn reads_since(&self, since: Mark, permission: &str, queries: &[ReadQuery]) -> Result<()> {
        self.issues()?;
        let wire = self.0.lock().unwrap();
        let matching = reads(&wire[since.0..]).map(|record| match &record.call {
            Call::Read {
                permission: id,
                query,
                ..
            } if id == permission => query,
            _ => &ReadQuery::Invalid,
        });
        if !matching.eq(queries) {
            return Err(Finding::ReadProof.into());
        }
        Ok(())
    }
}

fn reads(traffic: &[RequestRecord]) -> impl Iterator<Item = &RequestRecord> {
    traffic
        .iter()
        .filter(|record| matches!(record.call, Call::Read { .. }))
}

impl Log {
    pub fn same_call_read_retry(&self, read_count: usize) -> Result<()> {
        let calls = self.calls()?;
        let reads = self.reads_from(Mark::START);
        let retried = matches!(calls.get(calls.len().saturating_sub(3)..),
        Some([Call::Read { token: Some(first), .. }, Call::Token, Call::Read { token: Some(second), .. }])
            if *second == first + 1);
        if !retried || reads.len() != read_count {
            return Err(Finding::RetrySequence(calls).into());
        }
        Ok(())
    }
}

pub async fn check_expired(company: &Company, deadline: DateTime<Utc>) -> Result<()> {
    wait_until(deadline + TimeDelta::milliseconds(25)).await?;
    loop {
        let removal = company.text_removed(&[FIRST]);
        if removal.is_ok() || Utc::now() >= deadline + TimeDelta::seconds(1) {
            removal?;
            break;
        }
        sleep(Duration::from_millis(15)).await;
    }
    company.empty(HeldState::Expired).await
}

pub async fn wait_until(at: DateTime<Utc>) -> Result<()> {
    let delay = (at - Utc::now()).to_std().unwrap_or_default();
    if delay > Duration::from_secs(6) {
        return Err(
            FixtureError::new(format!("fixture deadline {at} exceeds the wait window")).into(),
        );
    }
    sleep(delay).await;
    Ok(())
}
