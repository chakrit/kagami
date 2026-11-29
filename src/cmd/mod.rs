//! The command line. Each command is a thin file that calls into the modules doing the
//! work; every failure maps to one exit class (`docs/spec/rust.md`, "Code layout").

mod inject;
mod layers;
mod run;
mod serve;
mod start;
mod status;
mod stop;

use std::ffi::OsString;
use std::net::SocketAddr;
use std::path::PathBuf;

use clap::{Parser, Subcommand};

use crate::cargo::CargoError;
use crate::config::{self, Config, ConfigError};
use crate::instance::InstanceError;
use crate::paths::{Paths, PathsError};
use crate::process::ProcessError;
use crate::runfile::RunFileError;
use crate::shim::ShimError;
use crate::upstream::UpstreamError;

pub const BUILD_IDENTITY: &str = concat!(
    env!("CARGO_PKG_VERSION"),
    " (",
    env!("KAGAMI_GIT_HASH"),
    ")"
);

/// A mirror and cache for public package registries.
#[derive(Debug, Parser)]
#[command(name = "kagami", version = BUILD_IDENTITY)]
pub struct Cli {
    /// Use this config file instead of searching for kagami.toml.
    #[arg(long, global = true, value_name = "PATH")]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run the cache server in the foreground.
    Serve {
        /// Listen here instead of loopback on the config's own port.
        #[arg(long, value_name = "ADDR:PORT")]
        listen: Option<SocketAddr>,
    },
    /// Start the cache server in the background and wait until it answers.
    Start {
        /// Listen here instead of loopback on the config's own port.
        #[arg(long, value_name = "ADDR:PORT")]
        listen: Option<SocketAddr>,
    },
    /// Stop the server running for the current config.
    Stop,
    /// List running servers with their config, address and cache sizes.
    Status,
    /// Run a command with its package tools pointed at kagami.
    Run {
        /// The command and its arguments, for example `cargo build`.
        #[arg(required = true, trailing_var_arg = true, allow_hyphen_values = true)]
        command: Vec<OsString>,
    },
    /// Point cargo at kagami for good, in cargo's own config.toml.
    Inject,
    /// Print the effective cache layers.
    Layers,
}

/// Error exit classes (ace `docs/spec/exit-codes.md`): success exits 0 and never flows
/// through `CmdError`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExitClass {
    Usage,
    Unavailable,
    Operational,
}

impl ExitClass {
    fn code(self) -> i32 {
        match self {
            Self::Usage => 1,
            Self::Unavailable => 2,
            Self::Operational => 3,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CmdError {
    #[error(transparent)]
    Paths(#[from] PathsError),
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Instance(#[from] InstanceError),
    #[error(transparent)]
    RunFile(#[from] RunFileError),
    #[error(transparent)]
    Cargo(#[from] CargoError),
    #[error(transparent)]
    Shim(#[from] ShimError),
    #[error(transparent)]
    Process(#[from] ProcessError),
    #[error(transparent)]
    Upstream(#[from] UpstreamError),
    #[error("cannot start the async runtime: {0}")]
    Runtime(std::io::Error),
    #[error("a server for {config} already runs at http://{address}")]
    AlreadyRunning { config: String, address: String },
    #[error("the server did not come up; its log is {}", log.display())]
    StartFailed { log: PathBuf },
    #[error("server process {pid} did not stop")]
    StopTimedOut { pid: u32 },
    #[error("cannot run {program}: {source}")]
    Spawn {
        program: String,
        source: std::io::Error,
    },
    #[error("{}: {source}", path.display())]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("a background task stopped: {0}")]
    Task(#[from] tokio::task::JoinError),
}

impl CmdError {
    fn class(&self) -> ExitClass {
        match self {
            Self::Paths(_) | Self::Config(_) => ExitClass::Usage,
            Self::Instance(InstanceError::NotRunning { .. })
            | Self::Upstream(_)
            | Self::Spawn { .. } => ExitClass::Unavailable,
            Self::Instance(_)
            | Self::RunFile(_)
            | Self::Cargo(_)
            | Self::Shim(_)
            | Self::Process(_)
            | Self::Runtime(_)
            | Self::AlreadyRunning { .. }
            | Self::StartFailed { .. }
            | Self::StopTimedOut { .. }
            | Self::Io { .. }
            | Self::Task(_) => ExitClass::Operational,
        }
    }
}

/// What every command gets: resolved paths and the `--config` flag.
struct Ctx {
    paths: Paths,
    config_flag: Option<PathBuf>,
}

impl Ctx {
    fn load(&self) -> Result<Config, CmdError> {
        let env = |key: &str| std::env::var(key).ok();

        Ok(config::load(
            &self.paths,
            self.config_flag.as_deref(),
            &env,
        )?)
    }
}

/// Runs the command and returns the process exit code.
pub fn run(cli: Cli, paths: Paths) -> i32 {
    let ctx = Ctx {
        paths,
        config_flag: cli.config,
    };

    match dispatch(&ctx, cli.command) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("kagami: {e}");
            e.class().code()
        }
    }
}

pub fn report_paths_error(e: PathsError) -> i32 {
    let error = CmdError::from(e);
    eprintln!("kagami: {error}");
    error.class().code()
}

fn dispatch(ctx: &Ctx, command: Command) -> Result<i32, CmdError> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(CmdError::Runtime)?;

    runtime.block_on(async {
        match command {
            Command::Serve { listen } => serve::run(ctx, listen).await,
            Command::Start { listen } => start::run(ctx, listen).await,
            Command::Stop => stop::run(ctx).await,
            Command::Status => status::run(ctx).await,
            Command::Run { command } => run::run(ctx, command).await,
            Command::Inject => inject::run(ctx),
            Command::Layers => layers::run(ctx),
        }
    })
}
