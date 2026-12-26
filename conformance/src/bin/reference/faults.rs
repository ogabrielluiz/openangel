use std::{fs, path::Path, time::Duration};

use chrono::{DateTime, Utc};
use openangel_conformance::{HeldState, Outcome, Result, Route, identifier};
use reqwest::{Client, Url, redirect::Policy};

use super::{
    held::{Expiry, Held, Permission, Saved},
    protocol::{ReadQuery, ReadResult, Remote, Reply},
    rules::Rules,
};

impl Rules {
    pub fn blocks_reconnect(self, held: &Held) -> bool {
        self.block_after_revoked && matches!(held, Held::Revoked)
    }

    pub async fn ask_when_connected(self, remote: &mut Remote) {
        if self.ask_when_connected {
            remote.ask().await;
        }
    }

    /// Whether a return's `iss` is the origin of the personal agent that was asked.
    pub fn valid_iss(self, issuer: &str, iss: Option<&str>) -> bool {
        self.ignore_iss
            || iss.map_or(self.allow_missing_iss, |iss| {
                iss == issuer || (self.compare_iss_as_url && Url::parse(iss) == Url::parse(issuer))
            })
    }

    pub fn valid_handle(self, expected: &str, actual: &str) -> bool {
        self.accept_wrong_handle || expected == actual
    }

    pub fn replayed(self, saved: &Saved) -> Outcome {
        if self.acknowledge_replay && saved.connected() {
            Outcome::Connected
        } else {
            Outcome::Ignored
        }
    }

    pub fn remember_attempt(self, path: &Path) -> Result<()> {
        if self.keep_attempt_on_restart {
            fs::write(path.with_extension("attempt"), [])?;
        }
        Ok(())
    }

    pub fn reports_restarted_attempt(self, path: &Path) -> bool {
        self.keep_attempt_on_restart && path.with_extension("attempt").is_file()
    }

    pub fn first_result(self, result: ReadResult) -> ReadResult {
        match (self.wait_on_missing, result) {
            (true, ReadResult::Missing) => ReadResult::Unusable,
            (_, result) => result,
        }
    }

    pub fn ask_handle(self, handle: &str) -> Option<&str> {
        (self.accept_bad_ask
            || (identifier(handle) && (!self.restrict_identifier_length || handle.len() <= 64)))
            .then_some(handle)
    }

    pub fn retries(self, asking: bool) -> u8 {
        if asking {
            self.ask_retries
        } else {
            self.read_retries
        }
    }

    pub fn pause(self) -> Duration {
        if self.retry_without_pause {
            Duration::ZERO
        } else {
            Duration::from_secs(1)
        }
    }

    pub async fn overlapping_remote(self, remote: &tokio::sync::Mutex<Remote>) -> Option<Remote> {
        if self.overlap_reads {
            Some(remote.lock().await.clone())
        } else {
            None
        }
    }

    pub fn start(self, mut state: Saved) -> Saved {
        let Some(saved) = &mut state.0 else {
            return state;
        };
        if self.forget_received {
            saved.received = 0;
        }
        saved.held = match (self.forget_on_restart, std::mem::take(&mut saved.held)) {
            (Some(HeldState::Active), Held::Active(_))
            | (Some(HeldState::Cleared), Held::Cleared)
            | (Some(HeldState::Revoked), Held::Revoked) => Held::None,
            (Some(HeldState::Expired), Held::Expired(Expiry::Permission)) => {
                Held::Expired(Expiry::Clock)
            }
            (_, held) => held,
        };
        state
    }

    pub fn persist(self, next: &Held) -> bool {
        let status = match next {
            Held::Cleared => Some(Outcome::Cleared),
            _ => next.terminal(),
        };
        self.skip_persist.is_none() || self.skip_persist != status
    }

    pub fn apply(
        self,
        saved: &Permission,
        reply: Option<Reply>,
        now: DateTime<Utc>,
    ) -> (Permission, Outcome) {
        let mut next = saved.clone();
        if self.compare_deleted_version
            && matches!(&reply, Some(Reply::Active(answer)) if answer.version < saved.received)
        {
            return (next, Outcome::Unreachable);
        }
        if let (Held::Active(old), Some(Reply::Active(new))) = (&saved.held, &reply) {
            if self.accept_lower_version && new.version < old.version {
                next.held = Held::Active(new.clone());
                return (next, Outcome::Updated);
            }
            if self.accept_changed_text && new.version == old.version {
                next.held = Held::Active(new.clone());
                return (next, Outcome::Unchanged);
            }
        }
        let (mut next, outcome) = saved.apply(reply, now, self.ignore_clock);
        if outcome == Outcome::Unreachable && self.drop_offline {
            next.held = Held::None;
        }
        if matches!(next.held, Held::Active(_))
            && match &saved.held {
                Held::None => self.drop_first,
                Held::Cleared => self.ignore_reshare,
                Held::Active(_) => {
                    (self.keep_old_version && outcome == Outcome::Updated)
                        || (self.keep_deadline && outcome == Outcome::Unchanged)
                }
                _ => false,
            }
        {
            next.held = saved.held.clone();
        }
        if self.clear_received && next.held == Held::Cleared {
            next.received = 0;
        }
        (next, outcome)
    }

    pub fn remote(self) -> Result<Remote> {
        let token = client(self.follow_token_redirect, self.long_token_timeout)?;
        let read = client(self.follow_read_redirect, self.long_read_timeout)?;
        Remote::from_env(
            token,
            read,
            client(self.follow_ask_redirect, self.long_ask_timeout)?,
            self,
        )
    }

    pub async fn before_ready(self, remote: &mut Remote) {
        if self.startup_call == Some(Route::Token) {
            remote.refresh_token().await;
        }
    }

    pub async fn read(
        self,
        remote: &mut Remote,
        terminal: Option<Outcome>,
        permission: &str,
        received: u64,
    ) -> ReadResult {
        if self.token_after_revocation && terminal == Some(Outcome::Revoked) {
            remote.refresh_token().await;
        }
        if terminal.is_none() || terminal == self.read_after_terminal {
            remote.read(permission, ReadQuery::Later(received)).await
        } else {
            ReadResult::Unusable
        }
    }
}

fn client(follow_redirect: bool, slow: bool) -> Result<Client> {
    let redirect = if follow_redirect {
        Policy::limited(1)
    } else {
        Policy::none()
    };
    let timeout = if slow {
        Duration::from_secs(5)
    } else {
        openangel_conformance::REQUEST_LIMIT
    };
    Ok(Client::builder()
        .timeout(timeout)
        .redirect(redirect)
        .no_proxy()
        .build()?)
}
