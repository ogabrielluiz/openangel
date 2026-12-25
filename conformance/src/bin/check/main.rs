mod error;
mod fixture;
mod observe;
mod personal;
mod process;
mod restores;
mod steps;

use std::{ffi::OsString, path::PathBuf, process::ExitCode};

use clap::{Parser, ValueEnum};
use error::{Result, StepError};
use openangel_conformance::{Case, Step};

#[derive(Parser)]
#[command(about = "Check a company agent against the OpenAngel recipient interface")]
struct Args {
    #[arg(
        long,
        default_value_os_t = default_agent(),
        help = "Personal agent binary (defaults to openangel-agent beside this executable)"
    )]
    agent: PathBuf,
    #[arg(long, hide = true)]
    findings_json: bool,
    #[arg(long, default_value = ".", help = "Directory for temporary test data")]
    work_dir: PathBuf,
    #[arg(
        long,
        help = "Allow a binary state file containing the exact UTF-8 answer bytes"
    )]
    binary_state: bool,
    #[arg(
        long,
        conflicts_with_all = ["steps", "cases", "list_steps", "findings_json"],
        help = "Check deletion and restore OA_STATE_PATH with current OA_FACTS_PATH"
    )]
    check_restores: bool,
    #[arg(long, value_delimiter = ',', help = "Run selected steps")]
    steps: Vec<Step>,
    #[arg(long, value_delimiter = ',', value_parser = Case::parse, help = "Run selected cases")]
    cases: Vec<Case>,
    #[arg(long)]
    list_steps: bool,
    #[arg(
        last = true,
        required_unless_present = "list_steps",
        help = "Company agent program and arguments after --"
    )]
    command: Vec<OsString>,
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<ExitCode> {
    let args = Args::parse();
    if !args.steps.is_empty()
        && let Some(case) = args
            .cases
            .iter()
            .find(|case| !args.steps.contains(&case.step()))
    {
        use clap::CommandFactory;
        Args::command()
            .error(
                clap::error::ErrorKind::ArgumentConflict,
                format!("case {} belongs to step {}", case.name(), name(case.step())),
            )
            .exit();
    }
    if args.list_steps {
        for &step in Step::value_variants() {
            println!(
                "{} | {} | {}",
                name(step),
                Case::for_step(step)
                    .into_iter()
                    .map(Case::name)
                    .collect::<Vec<_>>()
                    .join(", "),
                step.expected()
            );
        }
        return Ok(ExitCode::SUCCESS);
    }

    if let Err(error) = std::fs::create_dir_all(&args.work_dir) {
        println!("ERROR | could not create the work directory: {error}");
        return Ok(ExitCode::from(2));
    }

    if args.check_restores {
        return Ok(restores::report(&args).await);
    }

    let mut failed = false;
    let mut fixture_failed = false;
    for &step in Step::value_variants() {
        if !args.steps.is_empty() && !args.steps.contains(&step) {
            continue;
        }
        let mut ran = false;
        let mut passed = true;
        for case in Case::for_step(step) {
            if !args.cases.is_empty() && !args.cases.contains(&case) {
                continue;
            }
            ran = true;
            if let Err(error) = run(&args, case).await {
                passed = false;
                match error {
                    StepError::Company(finding) => {
                        failed = true;
                        if args.findings_json {
                            println!("{}", serde_json::to_string(&(step, finding.in_case(case)))?);
                        } else {
                            println!(
                                "FAIL {} | {} | {}.",
                                name(step),
                                case.name(),
                                finding.to_string().replace(['\r', '\n'], " ")
                            );
                        }
                    }
                    StepError::Fixture(error) => {
                        fixture_failed = true;
                        println!(
                            "ERROR {} | {} | {}",
                            name(step),
                            case.name(),
                            error.to_string().replace(['\r', '\n'], " ")
                        );
                    }
                }
            }
        }
        if ran && passed {
            println!("PASS {} | {}", name(step), step.expected());
        }
    }
    Ok(if fixture_failed {
        ExitCode::from(2)
    } else if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn name(step: Step) -> String {
    step.to_possible_value().unwrap().get_name().to_owned()
}

fn default_agent() -> PathBuf {
    std::env::current_exe()
        .map(|path| path.with_file_name("openangel-agent"))
        .unwrap_or_else(|_| PathBuf::from("openangel-agent"))
}

async fn run(args: &Args, case: Case) -> Result<()> {
    use openangel_conformance::{AlreadyConnectedCase, RefusedOriginCase, SingleCase};
    use personal::real::{AgentKind::*, Origin, Real};
    use steps::{boundaries, connecting, holding, reply, scripted_connection};
    let real = |kind| Real::start(args, kind);
    match case {
        Case::Single(SingleCase::Initial) => connecting::initial(real(KeepCurrent).await?).await,
        Case::Single(SingleCase::Connect) => connecting::connect(real(KeepCurrent).await?).await,
        Case::Single(SingleCase::Declined) => connecting::declined(real(KeepCurrent).await?).await,
        Case::Single(SingleCase::Connected) => {
            connecting::connected(real(KeepCurrent).await?).await
        }
        Case::OtherBrowser(case) => connecting::other_browser(real(KeepCurrent).await?, case).await,
        Case::Single(SingleCase::WrongHandle) => {
            connecting::wrong_handle(real(KeepCurrent).await?).await
        }
        Case::WrongAgent(case) => connecting::wrong_agent(real(KeepCurrent).await?, case).await,
        Case::Single(SingleCase::ReturnTwice) => {
            connecting::return_twice(real(KeepCurrent).await?).await
        }
        Case::MalformedReturn(case) => connecting::malformed(real(KeepCurrent).await?, case).await,
        Case::Single(SingleCase::SwappedPermission) => {
            connecting::swapped(real(KeepCurrent).await?).await
        }
        Case::Single(SingleCase::ReconnectFailed) => {
            scripted_connection::reconnect_failed(args).await
        }
        Case::Single(SingleCase::Reconnect) => {
            connecting::reconnect(real(KeepCurrent).await?).await
        }
        Case::AlreadyConnected(AlreadyConnectedCase::ConnectActive) => {
            connecting::already_connected(real(KeepCurrent).await?).await
        }
        Case::Single(SingleCase::ConnectAfterOver) => {
            connecting::after_over(real(KeepCurrent).await?).await
        }
        Case::Single(SingleCase::RestartAttempt) => {
            connecting::restart_attempt(real(KeepCurrent).await?).await
        }
        Case::Single(SingleCase::RepeatRead) => holding::repeat(real(KeepCurrent).await?).await,
        Case::Single(SingleCase::NewVersion) => {
            holding::new_version(real(KeepCurrent).await?).await
        }
        Case::Single(SingleCase::Unreachable) => {
            holding::unreachable(real(KeepCurrent).await?).await
        }
        Case::Single(SingleCase::SetAside) => holding::set_aside(real(KeepCurrent).await?).await,
        Case::Single(SingleCase::Reshare) => holding::reshare(real(KeepCurrent).await?).await,
        Case::Single(SingleCase::Revocation) => holding::revocation(real(KeepCurrent).await?).await,
        Case::Single(SingleCase::StopsReading) => {
            holding::stops_reading(real(KeepCurrent).await?).await
        }
        Case::Single(SingleCase::RestartRevoked) => {
            holding::restart_revoked(real(KeepCurrent).await?).await
        }
        Case::Single(SingleCase::UseBy) => holding::use_by(real(ShortKeepCurrent).await?).await,
        Case::Single(SingleCase::OfflineUseBy) => {
            holding::offline_use_by(real(ShortKeepCurrent).await?).await
        }
        Case::Single(SingleCase::ShareOnce) => holding::share_once(real(ShareOnce).await?).await,
        Case::NewToken(case) => reply::new_token(args, case).await,
        Case::NoRedirect(case) => reply::no_redirect(args, case).await,
        Case::Single(SingleCase::LowerVersion) => reply::lower_version(args).await,
        Case::Single(SingleCase::ChangedText) => reply::changed_text(args).await,
        Case::Reply(case) => reply::reject_replies(args, case).await,
        Case::Single(SingleCase::SlowReply) => reply::slow_reply(args).await,
        Case::SlowToken(case) => reply::slow_token(args, case).await,
        Case::UnknownMembers(case) => reply::unknown_members(args, case).await,
        Case::Single(SingleCase::RevokedTraffic) => {
            holding::revoked_traffic(real(KeepCurrent).await?).await
        }
        Case::Single(SingleCase::TerminalExpiry) => {
            holding::terminal_expiry(real(ShareOnce).await?).await
        }
        Case::Single(SingleCase::Received) => holding::received(real(KeepCurrent).await?).await,
        Case::Single(SingleCase::ReceivedAfterRestart) => {
            holding::received_after_restart(real(KeepCurrent).await?).await
        }
        Case::Single(SingleCase::RestartActive) => {
            holding::restart_active(real(KeepCurrent).await?).await
        }
        Case::Single(SingleCase::RestartCleared) => {
            holding::restart_cleared(real(KeepCurrent).await?).await
        }
        Case::Single(SingleCase::RestartExpired) => {
            holding::restart_expired(real(ShortKeepCurrent).await?).await
        }
        Case::Single(SingleCase::RevokedWithAnswer) => reply::revoked_with_answer(args).await,
        Case::BeforeAsked(case) => reply::before_asked(args, case).await,
        Case::AskUnusable(case) => scripted_connection::ask_unusable(args, case).await,
        Case::AskNewToken(case) => scripted_connection::ask_new_token(args, case).await,
        Case::Single(SingleCase::AskNoRedirect) => scripted_connection::ask_no_redirect(args).await,
        Case::FirstReadWaits(case) => scripted_connection::first_read_waits(args, case).await,
        Case::Single(SingleCase::FirstReadBroken) => {
            scripted_connection::first_read_broken(args).await
        }
        Case::FirstReadRefused(case) => scripted_connection::first_read_refused(args, case).await,
        Case::AttemptDeadline(case) => scripted_connection::attempt_deadline(args, case).await,
        Case::Single(SingleCase::OneReadAtATime) => {
            scripted_connection::one_read_at_a_time(args).await
        }
        Case::Single(SingleCase::Read404) => reply::read_404(args).await,
        Case::FirstReadTerminal(case) => scripted_connection::first_read_terminal(args, case).await,
        Case::Single(SingleCase::FirstReadEmpty) => {
            scripted_connection::first_read_empty(args).await
        }
        Case::Single(SingleCase::ExpiredOnArrival) => reply::expired_on_arrival(args).await,
        Case::Single(SingleCase::LowerAfterDeletion) => reply::lower_after_deletion(args).await,
        Case::Single(SingleCase::ExpiredWithAnswer) => reply::expired_with_answer(args).await,
        Case::Time(field, form) => boundaries::time_form(args, field, form).await,
        Case::WaitingOver(_) => boundaries::waiting_over(args).await,
        Case::ConnectedWithoutAnswer(case) => {
            boundaries::connected_without_answer(args, case).await
        }
        Case::RefusedOrigin(case) => {
            let origin = match case {
                RefusedOriginCase::LocalhostOrigin => Origin::Named,
                RefusedOriginCase::UnspecifiedOrigin => Origin::Unspecified,
            };
            boundaries::refused_origin(Real::with_origin(args, KeepCurrent, origin).await?).await
        }
        Case::SameOriginRedirect(case) => boundaries::same_redirect(args, case).await,
        Case::SlowBody(_) => boundaries::slow_body(args).await,
        Case::PermissiveLine(case) => boundaries::permissive_line(args, case).await,
        Case::IdentifierSize(case) => boundaries::identifier_size(args, case).await,
        Case::Deadline401(_) => boundaries::deadline_401(args).await,
        Case::Single(SingleCase::TokenRefused) => reply::token_refused(args).await,
    }
}
