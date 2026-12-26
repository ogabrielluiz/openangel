use std::{net::SocketAddr, path::PathBuf, sync::Arc, time::Duration};

use clap::{Parser, Subcommand};
use openangel_agent::{
    Agent, DEFAULT_CALL_SECONDS, DraftEffort, ModelDrafter, Origin, ScreenZone, TestActions,
    ports::{Checker, Clock, Drafter, FixedDrafter, OffsetClock, RandomIds, SystemClock},
};

#[derive(Parser)]
#[command(version, about = "OpenAngel reference personal agent")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    Serve {
        #[arg(long, default_value = "127.0.0.1:8787")]
        listen: SocketAddr,
        #[arg(long)]
        data_dir: PathBuf,
        #[arg(
            long,
            value_name = "FILE",
            help = "Keep the record of your decisions in this file. Pick a place that restoring the data directory does not change"
        )]
        record: Option<PathBuf>,
        #[arg(long)]
        draft_file: Option<PathBuf>,
        #[arg(long, help = "Move the clock using a file (demo and tests only)")]
        clock_offset_file: Option<PathBuf>,
        #[command(flatten)]
        model: ModelArgs,
        #[arg(long)]
        origin: Option<Origin>,
        #[arg(
            long,
            help = "Let the signed-in owner register an app from its browser request"
        )]
        allow_registration: bool,
        #[arg(long, default_value = "local")]
        time_zone: ScreenZone,
    },
}

#[derive(clap::Args)]
struct ModelArgs {
    #[arg(long, requires = "draft_model", conflicts_with = "draft_file")]
    draft_endpoint: Option<String>,
    #[arg(long, requires = "draft_endpoint")]
    draft_model: Option<String>,
    #[arg(long, requires = "draft_endpoint")]
    draft_key_file: Option<PathBuf>,
    #[arg(long, value_enum, default_value = "low")]
    draft_effort: DraftEffort,
    #[arg(long, default_value_t = DEFAULT_CALL_SECONDS, value_parser = clap::value_parser!(u64).range(1..))]
    draft_timeout_seconds: u64,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let Command::Serve {
        listen,
        data_dir,
        record,
        draft_file,
        clock_offset_file,
        model,
        origin,
        allow_registration,
        time_zone,
    } = Cli::parse().command;
    if !listen.ip().is_loopback() {
        return Err("The HTTP listener must bind to loopback.".into());
    }
    let listener = tokio::net::TcpListener::bind(listen).await?;
    let address = listener.local_addr()?;
    let origin =
        origin.unwrap_or_else(|| format!("http://{address}").parse().expect("listen origin"));
    let actions = if std::env::var("OPENANGEL_TEST_ACTIONS").as_deref() == Ok("1") {
        let actions = TestActions::for_origin(&origin)?;
        eprintln!("WARNING: OPENANGEL_TEST_ACTIONS=1 allows scripted sharing decisions.");
        actions
    } else {
        TestActions::default()
    };
    let clock: Arc<dyn Clock> = match clock_offset_file {
        Some(file) => {
            eprintln!("The clock can be moved by the file {file:?} (demo and tests only).");
            Arc::new(OffsetClock::new(file))
        }
        None => Arc::new(SystemClock),
    };
    let ids = Arc::new(RandomIds);
    let mut checker: Option<Arc<dyn Checker>> = None;
    let port: Arc<dyn Drafter> = if let Some(endpoint) = model.draft_endpoint {
        let local = Arc::new(ModelDrafter::new(
            endpoint.parse()?,
            model.draft_model.expect("endpoint requires a model"),
            model.draft_key_file.as_deref(),
            model.draft_effort,
        )?);
        checker = Some(local.clone());
        local
    } else if let Some(file) = draft_file {
        Arc::new(FixedDrafter::from_file(&file)?)
    } else {
        Arc::new(FixedDrafter::default())
    };
    let agent = Agent::open_with_checker(
        &data_dir,
        record.as_deref(),
        clock,
        ids,
        port,
        checker,
        Duration::from_secs(model.draft_timeout_seconds),
    )?
    .with_registration(allow_registration);
    let token_path = Agent::owner_token_path(&data_dir);
    let router = agent.router_with_test_actions(&origin, time_zone, actions);
    eprintln!("Owner token file: {}", token_path.display());
    eprintln!("Listening on {address}");
    tokio::select! {
        result = agent.run() => result?,
        result = axum::serve(listener, router) => result?,
    }
    Ok(())
}
