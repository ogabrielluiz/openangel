use std::{process::ExitCode, time::Duration};

use chrono::{DateTime, TimeDelta, Utc};
use openangel_conformance::{Finding, HeldState, Outcome};
use tokio::time::sleep;

use crate::{
    Args,
    error::{Result, StepError},
    fixture::{ANSWERS, AnswerCopy, FIRST, SECOND, V1, V2, check_empty},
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

    async fn delete(self, f: &Real, deadline: DateTime<Utc>) -> Result<AfterRestore> {
        match self {
            Self::Replacement => {
                replace(f).await?;
                Ok(AfterRestore::Open(V2))
            }
            Self::Clearance => {
                replace(f).await?;
                f.change_answer(None).await?;
                holding::later_read(f, Outcome::Cleared, V2.version).await?;
                verify_empty(f, HeldState::Cleared).await?;
                Ok(AfterRestore::Cleared)
            }
            Self::Revocation => {
                f.revoke().await?;
                holding::later_read(f, Outcome::Revoked, V1.version).await?;
                verify_empty(f, HeldState::Revoked).await?;
                Ok(AfterRestore::Revoked)
            }
            Self::PermissionExpiry => {
                let quiet = f.relay.log.mark();
                clock_deletion(f, deadline).await?;
                wait_until(f.ask_by()? + TimeDelta::milliseconds(25)).await?;
                f.company.recovery()?.inspect(ANSWERS)?;
                f.relay.log.quiet_since(quiet)?;
                holding::later_read(f, Outcome::PermissionExpired, V1.version).await?;
                verify_empty(f, HeldState::Expired).await?;
                Ok(AfterRestore::PermissionExpired)
            }
            Self::UseBy => {
                let quiet = f.relay.log.mark();
                clock_deletion(f, deadline).await?;
                f.relay.log.quiet_since(quiet)?;
                Ok(AfterRestore::Open(V1))
            }
        }
    }
}

enum AfterRestore {
    Open(AnswerCopy<'static>),
    Cleared,
    Revoked,
    PermissionExpired,
}

impl AfterRestore {
    fn state(&self) -> HeldState {
        match self {
            Self::Cleared => HeldState::Cleared,
            Self::Revoked => HeldState::Revoked,
            Self::Open(_) | Self::PermissionExpired => HeldState::Expired,
        }
    }

    async fn sync(self, f: &Real) -> Result<()> {
        let before = f.relay.log.mark();
        match self {
            Self::Open(answer) => {
                let deleted = if answer.version == V2.version {
                    &[FIRST][..]
                } else {
                    &[]
                };
                holding::later_read(f, Outcome::Updated, answer.version).await?;
                f.company.recovery()?.inspect(deleted)?;
                holding::keep_current_deadline(f, answer).await?;
                f.company.recovery()?.inspect(deleted)
            }
            Self::Cleared => {
                holding::later_read(f, Outcome::Cleared, V2.version).await?;
                verify_empty(f, self.state()).await
            }
            Self::Revoked | Self::PermissionExpired => {
                let outcome = if matches!(self, Self::Revoked) {
                    Outcome::Revoked
                } else {
                    Outcome::PermissionExpired
                };
                f.company.sync(outcome).await?;
                f.relay.log.quiet_since(before)?;
                verify_empty(f, self.state()).await?;
                f.relay.log.quiet_since(before)
            }
        }
    }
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
            Err(StepError::Fixture(_)) => {
                status = 2;
                println!("ERROR {name} | {phase} | fixture operation failed");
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
    let expected = scenario.delete(&f, deadline).await?;
    let quiet = f.relay.log.mark();
    *phase = "restore";
    f.company.stop().await?;
    f.company.install_backup(&backup)?;
    check_launch(&mut f, expected.state()).await?;
    f.relay.log.quiet_since(quiet)?;
    *phase = "second restart";
    f.company.stop().await?;
    check_launch(&mut f, expected.state()).await?;
    f.relay.log.quiet_since(quiet)?;

    *phase = "sync";
    expected.sync(&f).await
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
