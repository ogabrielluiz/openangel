mod browser;
mod faults;
mod held;
mod line;
mod protocol;
mod recovery;
mod rules;
mod validation;

use std::{env, path::PathBuf, sync::Arc, time::Duration};

use axum::{
    Json, Router,
    extract::{RawQuery, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use clap::Parser;
use openangel_conformance::{AttemptState, Fault, Outcome, Result};
use serde_json::{Value, json};
use tokio::{
    net::TcpListener,
    sync::Mutex,
    time::{Instant, sleep, sleep_until, timeout},
};

use browser::{matches_session, return_params};
use held::{Held, Permission, Saved};
use protocol::{ReadQuery, ReadResult, Remote, Request};
use recovery::{RecoveryStore, SAVE_ERROR};
use rules::Rules;

#[derive(Parser)]
struct Args {
    #[arg(long)]
    break_rule: Option<Fault>,
}

#[derive(Default)]
enum Attempt {
    #[default]
    None,
    Unverified,
    Browser {
        request: Request,
        session: String,
    },
    Reading {
        request: Request,
        permission: String,
        retry_at: Instant,
    },
}

#[derive(Default)]
struct Current {
    saved: Saved,
    reading: bool,
    store_failed: bool,
    attempt: Attempt,
    other_attempts: Vec<Attempt>,
}

impl Current {
    fn check_store(&mut self, result: Result<()>) -> Result<()> {
        if result.is_err() {
            self.store_failed = true;
            self.saved = Saved::default();
        }
        result
    }
}

struct Recipient {
    file: PathBuf,
    store: RecoveryStore,
    faults: Rules,
    issuer: String,
    current: Mutex<Current>,
    remote: Mutex<Remote>,
}

enum FirstRead {
    Connected(Outcome),
    Refused,
    Waiting,
    Late,
}

impl Recipient {
    fn save(&self, current: &mut Current, saved: Permission, reading: bool) -> Result<()> {
        if current.saved.0.as_ref() != Some(&saved) || current.reading != reading {
            if self.faults.persist(&saved.held) {
                let result = if reading {
                    self.store.redact_during_read(&saved)
                } else {
                    self.store.save(&saved)
                };
                current.check_store(result)?;
            }
            current.saved = Saved(Some(saved));
            current.reading = reading;
        }
        Ok(())
    }

    fn settle(&self, current: &mut Current) -> Result<()> {
        if current.store_failed {
            return Err(SAVE_ERROR.into());
        }
        let now = Utc::now();
        if !self.faults.ignore_clock
            && let Some(permission) = &current.saved.0
            && matches!(&permission.held, Held::Active(answer) if answer.use_by <= now)
        {
            let mut next = permission.clone();
            next.held = Held::Expired(held::Expiry::Clock);
            self.save(current, next, current.reading)?;
        }
        if !self.faults.ignore_decide_by
            && matches!(&current.attempt, Attempt::Browser { request, .. } | Attempt::Reading { request, .. } if request.decide_by <= now)
        {
            current.attempt = Attempt::None;
        }
        Ok(())
    }

    async fn connect(&self, headers: HeaderMap) -> Result<(Outcome, Option<(String, String)>)> {
        let mut remote = self.remote.lock().await;
        {
            let mut current = self.current.lock().await;
            self.settle(&mut current)?;
            let starts_again = self.faults.start_without_held_text
                && !matches!(current.saved.held(), Held::Active(_));
            if (current.saved.connected() && !starts_again)
                || self.faults.blocks_reconnect(current.saved.held())
            {
                drop(current);
                self.faults.ask_when_connected(&mut remote).await;
                return Ok((Outcome::Connected, None));
            }
            if let Attempt::Browser { request, session } = &current.attempt
                && self.faults.reuse_attempt
            {
                return Ok((
                    Outcome::Started,
                    Some((remote.connect_url(&request.handle), session.clone())),
                ));
            }
            if !self.faults.keep_attempt_on_ask_failure {
                let old = std::mem::take(&mut current.attempt);
                if self.faults.keep_attempts_per_browser
                    && matches!(&old, Attempt::Browser { session, .. } if !matches_session(&headers, session))
                {
                    current.other_attempts.push(old);
                }
            }
        }
        let Some(request) = remote.ask().await else {
            if self.faults.open_attempt_on_unusable_ask && remote.valid_origin() {
                self.current.lock().await.attempt = Attempt::Unverified;
            }
            return Ok((Outcome::Unreachable, None));
        };
        let go_to = remote.connect_url(&request.handle);
        let mut random = [0; 32];
        getrandom::fill(&mut random).map_err(|error| error.to_string())?;
        let session = URL_SAFE_NO_PAD.encode(random);
        self.faults.remember_attempt(&self.file)?;
        let mut current = self.current.lock().await;
        current.attempt = if request.decide_by > Utc::now() || self.faults.ignore_decide_by {
            Attempt::Browser {
                request,
                session: session.clone(),
            }
        } else {
            Attempt::None
        };
        Ok((Outcome::Started, Some((go_to, session))))
    }

    async fn returned(&self, query: Option<String>, headers: HeaderMap) -> Result<Outcome> {
        let query = query.as_deref().unwrap_or_default();
        let Some((handle, permission)) = return_params(query, &self.issuer, self.faults) else {
            return Ok(Outcome::Ignored);
        };
        let mut remote = self.remote.lock().await;
        {
            let mut current = self.current.lock().await;
            self.settle(&mut current)?;
            let other_browser = current.other_attempts.iter().position(|attempt| {
                matches!(attempt, Attempt::Browser { request, session } if
                    request.handle == handle && request.decide_by > Utc::now() && matches_session(&headers, session))
            });
            let attempt = if let Some(index) = other_browser {
                current.other_attempts.swap_remove(index)
            } else {
                std::mem::take(&mut current.attempt)
            };
            let Attempt::Browser { request, session } = attempt else {
                current.attempt = attempt;
                return Ok(self.faults.replayed(&current.saved));
            };
            if !self.faults.valid_handle(&request.handle, &handle)
                || (!self.faults.accept_other_browser && !matches_session(&headers, &session))
            {
                current.attempt = Attempt::Browser { request, session };
                return Ok(Outcome::Ignored);
            }
            if permission.is_none() && self.faults.keep_declined {
                current.attempt = Attempt::Browser { request, session };
                return Ok(Outcome::NotShared);
            }
            let Some(permission) = permission else {
                return Ok(Outcome::NotShared);
            };
            current.attempt = Attempt::Reading {
                request,
                permission,
                retry_at: Instant::now(),
            };
        }
        Ok(match self.first_read(&mut remote).await? {
            FirstRead::Connected(_) => {
                if self.faults.refresh_when_idle {
                    let mut remote = remote.clone();
                    tokio::spawn(async move {
                        sleep(Duration::from_millis(150)).await;
                        remote.refresh_token().await;
                    });
                }
                Outcome::Connected
            }
            FirstRead::Refused => Outcome::Refused,
            FirstRead::Waiting => Outcome::Waiting,
            FirstRead::Late => Outcome::Ignored,
        })
    }

    async fn first_read(&self, remote: &mut Remote) -> Result<FirstRead> {
        let (handle, permission, decide_by, retry_at) = {
            let current = self.current.lock().await;
            let Attempt::Reading {
                request,
                permission,
                retry_at,
            } = &current.attempt
            else {
                return Ok(FirstRead::Late);
            };
            (
                request.handle.clone(),
                permission.clone(),
                request.decide_by,
                *retry_at,
            )
        };
        let Some(window) = remaining(decide_by) else {
            self.current.lock().await.attempt = Attempt::None;
            return Ok(FirstRead::Late);
        };
        let entered = Instant::now();
        let mut started = entered;
        let exchange = async {
            sleep_until(retry_at).await;
            started = Instant::now();
            remote.read(&permission, ReadQuery::First(&handle)).await
        };
        let accept_late = self.faults.ignore_decide_by_in_flight;
        let result = if accept_late {
            Ok(exchange.await)
        } else {
            timeout(window, exchange).await
        };
        let mut current = self.current.lock().await;
        self.settle(&mut current)?;
        if (matches!(current.attempt, Attempt::None) && !accept_late) || result.is_err() {
            current.attempt = Attempt::None;
            return Ok(FirstRead::Late);
        }
        match self.faults.first_result(result.unwrap()) {
            ReadResult::Valid(reply) => {
                let saved = Permission::new(permission);
                let (saved, outcome) = self.faults.apply(&saved, Some(reply), Utc::now());
                self.save(&mut current, saved, false)?;
                current.attempt = Attempt::None;
                Ok(FirstRead::Connected(outcome))
            }
            ReadResult::Missing => {
                if !self.faults.keep_refused_attempt {
                    current.attempt = Attempt::None;
                }
                Ok(FirstRead::Refused)
            }
            ReadResult::Unusable => {
                if let Attempt::Reading { retry_at, .. } = &mut current.attempt {
                    let from = if self.faults.pause_from_start {
                        started
                    } else {
                        Instant::now()
                    };
                    *retry_at = from + self.faults.pause();
                }
                Ok(FirstRead::Waiting)
            }
        }
    }

    async fn sync(&self) -> Result<Outcome> {
        if let Some(mut remote) = self.faults.overlapping_remote(&self.remote).await {
            return self.sync_with(&mut remote).await;
        }
        self.sync_with(&mut *self.remote.lock().await).await
    }

    async fn sync_with(&self, remote: &mut Remote) -> Result<Outcome> {
        let (permission, received, terminal) = {
            let mut current = self.current.lock().await;
            self.settle(&mut current)?;
            if matches!(current.attempt, Attempt::Reading { .. })
                && !(self.faults.prefer_over_while_waiting
                    && current.saved.held().terminal().is_some())
            {
                drop(current);
                return Ok(match self.first_read(remote).await? {
                    FirstRead::Connected(outcome) => outcome,
                    FirstRead::Refused => Outcome::Refused,
                    FirstRead::Waiting | FirstRead::Late => Outcome::Unreachable,
                });
            }
            let Some(saved) = &current.saved.0 else {
                return Ok(Outcome::NotConnected);
            };
            let terminal = saved.held.terminal();
            let read = (saved.id.clone(), saved.received, terminal);
            if terminal.is_none()
                && !self.faults.overlap_reads
                && self.faults.skip_persist.is_none()
            {
                let result = self.store.begin_read(saved);
                current.check_store(result)?;
                current.reading = true;
            }
            read
        };
        let reply = self
            .faults
            .read(remote, terminal, &permission, received)
            .await;
        if let Some(outcome) = terminal {
            return Ok(outcome);
        }
        let mut current = self.current.lock().await;
        self.settle(&mut current)?;
        let Some(saved) = &current.saved.0 else {
            return Ok(Outcome::NotConnected);
        };
        let (next, outcome) = match reply {
            ReadResult::Valid(reply) => self.faults.apply(saved, Some(reply), Utc::now()),
            ReadResult::Missing if self.faults.drop_answer_on_404 => {
                let mut next = saved.clone();
                next.held = Held::Cleared;
                (next, Outcome::Unreachable)
            }
            _ if self.faults.trust_unusable_read => (saved.clone(), Outcome::Unchanged),
            _ => self.faults.apply(saved, None, Utc::now()),
        };
        self.save(&mut current, next, false)?;
        Ok(outcome)
    }
}

fn remaining(at: DateTime<Utc>) -> Option<Duration> {
    (at - Utc::now())
        .to_std()
        .ok()
        .filter(|delay| !delay.is_zero())
}

type View = std::result::Result<Json<Value>, StatusCode>;

async fn personalization(State(recipient): State<Arc<Recipient>>) -> View {
    let mut current = recipient.current.lock().await;
    recipient.settle(&mut current).map_err(internal)?;
    let held = if recipient.faults.start_cleared && current.saved.0.is_none() {
        &Held::Cleared
    } else {
        current.saved.held()
    };
    let mut report = held.report();
    if recipient.faults.shift_reported_deadline
        && let Held::Active(answer) = held
    {
        report["useBy"] = json!(answer.use_by + chrono::TimeDelta::seconds(1));
    }
    report["attempt"] = json!(if matches!(current.attempt, Attempt::None)
        && !recipient.faults.reports_restarted_attempt(&recipient.file)
    {
        AttemptState::None
    } else {
        AttemptState::Open
    });
    Ok(Json(report))
}

async fn connect(
    State(recipient): State<Arc<Recipient>>,
    request_headers: HeaderMap,
) -> std::result::Result<(HeaderMap, Json<Value>), StatusCode> {
    let (outcome, browser) = recipient.connect(request_headers).await.map_err(internal)?;
    let mut headers = HeaderMap::new();
    let mut body = json!({"outcome":outcome});
    if let Some((go_to, session)) = browser {
        body["goTo"] = json!(go_to);
        headers.insert(
            header::SET_COOKIE,
            HeaderValue::from_str(&format!(
                "oa_session={session}; Path=/; HttpOnly; SameSite=Lax"
            ))
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?,
        );
    }
    Ok((headers, Json(body)))
}

async fn returned(
    State(recipient): State<Arc<Recipient>>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> View {
    outcome(recipient.returned(query, headers).await)
}

async fn synchronize(State(recipient): State<Arc<Recipient>>) -> View {
    let result = tokio::spawn(async move { recipient.sync().await })
        .await
        .map_err(|error| internal(error.into()))?;
    outcome(result)
}

fn outcome(result: Result<Outcome>) -> View {
    result
        .map(|value| Json(json!({"outcome":value})))
        .map_err(internal)
}

fn internal(error: openangel_conformance::Error) -> StatusCode {
    eprintln!("{error}");
    StatusCode::INTERNAL_SERVER_ERROR
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<()> {
    let faults = Rules::new(Args::parse().break_rule);
    let file = PathBuf::from(env::var_os("OA_STATE_PATH").ok_or("missing OA_STATE_PATH")?);
    let mut remote = faults.remote()?;
    let store = RecoveryStore::open(&file, env::var_os("OA_FACTS_PATH"), remote.registration())?;
    let current = Current {
        saved: faults.start(store.load((!faults.ignore_clock).then(Utc::now))?),
        ..Current::default()
    };
    faults.before_ready(&mut remote).await;
    let recipient = Recipient {
        file,
        store,
        faults,
        issuer: remote.issuer(),
        current: Mutex::new(current),
        remote: Mutex::new(remote),
    };
    recipient.settle(&mut *recipient.current.lock().await)?;
    let recipient = Arc::new(recipient);
    let router = Router::new()
        .route("/personalization", get(personalization))
        .route("/connect", post(connect))
        .route("/return", get(returned))
        .route("/sync", post(synchronize))
        .with_state(recipient.clone());
    let listener = TcpListener::bind(env::var("OA_LISTEN_ADDR")?).await?;
    tokio::select! {
        result = axum::serve(listener, router) => result?,
        result = async {
            loop {
                sleep(Duration::from_millis(25)).await;
                let mut current = recipient.current.lock().await;
                if !current.store_failed {
                    recipient.settle(&mut current)?;
                }
            }
            #[allow(unreachable_code)]
            Ok::<(), openangel_conformance::Error>(())
        } => result?,
    }
    Ok(())
}
