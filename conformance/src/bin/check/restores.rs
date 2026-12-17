use std::{process::ExitCode, time::Duration};

use chrono::{DateTime, TimeDelta, Utc};
use openangel_conformance::{Finding, HeldState, Outcome};
use tokio::time::sleep;

use crate::{
    Args,
    error::{FixtureError, Result, StepError},
    fixture::{ANSWERS, FIRST, SECOND, V1, V2, check_empty},
    observe::wait_until,
    personal::real::{AgentKind, Real},
    steps::holding,
};

#[derive(Clone, Copy)]
enum Scenario {
    Replacement,
    Clearance,
    Revocation,
    PermissionExpiry,
    UseBy,
}

impl Scenario {
    const ALL: [Self; 5] = [
        Self::Replacement,
        Self::Clearance,
        Self::Revocation,
        Self::PermissionExpiry,
        Self::UseBy,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Replacement => "replacement",
            Self::Clearance => "clearance",
            Self::Revocation => "revocation",
            Self::PermissionExpiry => "permission-expiry",
            Self::UseBy => "use-by",
        }
    }

    fn kind(self) -> AgentKind {
        match self {
            Self::PermissionExpiry => AgentKind::ShareOnce,
            Self::UseBy => AgentKind::ShortKeepCurrent,
            _ => AgentKind::KeepCurrent,
        }
    }

    fn restored_state(self) -> HeldState {
        match self {
            Self::Clearance => HeldState::Cleared,
            Self::Revocation => HeldState::Revoked,
            Self::Replacement | Self::PermissionExpiry | Self::UseBy => HeldState::Expired,
        }
    }

    fn deleted_at_shutdown(self) -> &'static [&'static str] {
        match self {
            Self::Replacement => &[FIRST],
            _ => ANSWERS,
        }
    }

    async fn delete(self, f: &Real, deadline: DateTime<Utc>) -> Result<()> {
        match self {
            Self::Replacement => replace(f).await,
            Self::Clearance => {
                replace(f).await?;
                f.change_answer(None).await?;
                holding::later_read(f, Outcome::Cleared, V2.version).await?;
                verify_empty(f, HeldState::Cleared).await
            }
            Self::Revocation => {
                f.revoke().await?;
                holding::later_read(f, Outcome::Revoked, V1.version).await?;
                verify_empty(f, HeldState::Revoked).await
            }
            Self::PermissionExpiry | Self::UseBy => {
                let quiet = f.relay.log.mark();
                clock_deletion(f, deadline).await?;
                if matches!(self, Self::UseBy) {
                    return f.relay.log.quiet_since(quiet);
                }
                wait_until(f.ask_by()? + TimeDelta::milliseconds(25)).await?;
                f.company.recovery()?.inspect(ANSWERS)?;
                f.relay.log.quiet_since(quiet)?;
                holding::later_read(f, Outcome::PermissionExpired, V1.version).await?;
                verify_empty(f, HeldState::Expired).await
            }
        }
    }

    async fn sync(self, f: &mut Real) -> Result<()> {
        let deleted = match self {
            Self::Replacement | Self::UseBy => {
                let (answer, deleted): (_, &[&str]) = match self {
                    Self::Replacement => (V2, &[FIRST]),
                    _ => (V1, &[]),
                };
                holding::later_read(f, Outcome::Updated, answer.version).await?;
                f.company.recovery()?.inspect(deleted)?;
                holding::keep_current_deadline(f, answer).await?;
                f.company.recovery()?.inspect(deleted)?;
                deleted
            }
            Self::Clearance => {
                holding::later_read(f, Outcome::Cleared, V2.version).await?;
                verify_empty(f, HeldState::Cleared).await?;
                ANSWERS
            }
            Self::Revocation | Self::PermissionExpiry => {
                let quiet = f.relay.log.mark();
                let outcome = if matches!(self, Self::Revocation) {
                    Outcome::Revoked
                } else {
                    Outcome::PermissionExpired
                };
                f.company.sync(outcome).await?;
                f.relay.log.quiet_since(quiet)?;
                verify_empty(f, self.restored_state()).await?;
                f.relay.log.quiet_since(quiet)?;
                ANSWERS
            }
        };
        stop_and_check(f, deleted).await
    }
}

async fn stop_and_check(f: &mut Real, deleted: &[&str]) -> Result<()> {
    let quiet = f.relay.log.mark();
    f.company.stop().await?;
    f.company.recovery()?.inspect(deleted)?;
    f.relay.log.quiet_since(quiet)
}

pub async fn report(args: &Args) -> ExitCode {
    let mut status = 0;
    for scenario in Scenario::ALL {
        let mut phase = "setup";
        let name = scenario.name();
        match run(args, scenario, &mut phase).await {
            Ok(()) => println!("PASS {name} | deletion and one-file restore"),
            Err(StepError::Company(finding)) => {
                status = status.max(1);
                match finding {
                    Finding::CompanyCall(_) => {
                        println!("FAIL {name} | {phase} | a company HTTP request failed")
                    }
                    Finding::Ready(_) => {
                        println!("FAIL {name} | {phase} | the company agent did not become ready")
                    }
                    _ => println!("FAIL {name} | {phase} | {finding}"),
                }
            }
            Err(StepError::Fixture(error)) => {
                status = 2;
                match error {
                    FixtureError::Spawn { .. } => println!("ERROR {name} | {phase} | {error}"),
                    FixtureError::Operation(_) => {
                        println!("ERROR {name} | {phase} | fixture operation failed")
                    }
                }
            }
        }
    }
    ExitCode::from(status)
}

async fn run(args: &Args, scenario: Scenario, phase: &mut &str) -> Result<()> {
    let mut f = Real::start(args, scenario.kind()).await?;
    let deadline = if matches!(scenario, Scenario::PermissionExpiry) {
        holding::share_once_first(&mut f).await?
    } else {
        holding::first(&mut f).await?
    };

    *phase = "active restart";
    let backup = f.company.recovery()?.snapshot(FIRST)?;
    let quiet = f.relay.log.mark();
    holding::observe_before("active restart", deadline, async {
        f.company.kill()?;
        let first = f.company.launch_recovery(&[]).await?;
        f.company.same_answer_state(&first, V1, deadline)?;
        f.company.recovery()?.inspect(&[])?;
        f.relay.log.quiet_since(quiet)
    })
    .await?;

    *phase = "delete";
    scenario.delete(&f, deadline).await?;
    let quiet = f.relay.log.mark();
    *phase = "restore";
    stop_and_check(&mut f, scenario.deleted_at_shutdown()).await?;
    f.company.install_backup(&backup)?;
    check_launch(&mut f, scenario.restored_state()).await?;
    f.relay.log.quiet_since(quiet)?;
    *phase = "second restart";
    stop_and_check(&mut f, ANSWERS).await?;
    check_launch(&mut f, scenario.restored_state()).await?;
    f.relay.log.quiet_since(quiet)?;

    *phase = "sync";
    scenario.sync(&mut f).await
}

async fn replace(f: &Real) -> Result<()> {
    f.change_answer(Some(SECOND)).await?;
    holding::later_read(f, Outcome::Updated, V1.version).await?;
    f.company.recovery()?.inspect(&[FIRST])?;
    holding::keep_current_deadline(f, V2).await?;
    f.company.recovery()?.inspect(&[FIRST])
}

async fn verify_empty(f: &Real, state: HeldState) -> Result<()> {
    f.company.recovery()?.inspect(ANSWERS)?;
    f.company.empty(state).await?;
    f.company.recovery()?.inspect(ANSWERS)
}

async fn check_launch(f: &mut Real, state: HeldState) -> Result<()> {
    let first = f.company.launch_recovery(ANSWERS).await?;
    check_empty(&first, state)?;
    sleep(Duration::from_millis(75)).await;
    f.company.recovery()?.inspect(ANSWERS)
}

async fn clock_deletion(f: &Real, deadline: DateTime<Utc>) -> Result<()> {
    wait_until(deadline + TimeDelta::milliseconds(25)).await?;
    loop {
        match f.company.recovery()?.inspect(ANSWERS) {
            Err(StepError::Company(Finding::RecoveryCopy(location)))
                if location == "a state file" && Utc::now() < deadline + TimeDelta::seconds(1) =>
            {
                sleep(Duration::from_millis(15)).await;
            }
            result => {
                result?;
                break;
            }
        }
    }
    f.company.empty(HeldState::Expired).await?;
    f.company.recovery()?.inspect(ANSWERS)
}
