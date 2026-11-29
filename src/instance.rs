//! A server for one config: claiming and binding it, running it with its run file,
//! finding one that already runs, and starting one in the background
//! (`docs/spec/cli.md`, "Server lifecycle").

use std::fs::{self, OpenOptions};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

use reqwest::Url;
use tokio::net::TcpListener;

use crate::cargo::Cargo;
use crate::config::{Config, Origin};
use crate::layer::Layer;
use crate::process;
use crate::runfile::{self, Claim, RunFile, RunFileError};
use crate::server::{self, App, STATUS_PATH, Status};
use crate::upstream::{Client, UpstreamError};

/// A server binds and writes its run file within milliseconds; this many checks spaced
/// this far apart is the whole allowance for one to come up.
const CHECKS: u32 = 40;
const CHECK_EVERY: Duration = Duration::from_millis(50);

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, thiserror::Error)]
pub enum InstanceError {
    #[error("no kagami server is running for {config}")]
    NotRunning { config: String },
    #[error("a server for {config} already runs at http://{address}")]
    AlreadyRunning { config: String, address: String },
    #[error("another server for {config} holds the claim but does not answer")]
    ClaimedSilent { config: String },
    #[error("version mismatch: server v{server}, client v{client}")]
    VersionMismatch { server: String, client: String },
    #[error("cannot listen on {addr}: {source}; pass --listen <addr:port> to pick another")]
    Bind {
        addr: SocketAddr,
        source: std::io::Error,
    },
    #[error("the server did not come up; its log is {}", log.display())]
    StartFailed { log: PathBuf },
    #[error("cannot run kagami serve: {0}")]
    Spawn(std::io::Error),
    #[error("{}: {source}", path.display())]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error(transparent)]
    RunFile(#[from] RunFileError),
    #[error(transparent)]
    Upstream(#[from] UpstreamError),
}

/// How [`ensure`] came by its server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    Running,
    Started,
}

impl Found {
    pub fn label(self) -> &'static str {
        match self {
            Self::Running => "already running",
            Self::Started => "started",
        }
    }
}

/// A claimed config, its bound listener, and the app it will serve.
pub struct Bound {
    listener: TcpListener,
    app: Arc<App>,
    run_path: PathBuf,
    _claim: Claim,
}

impl Bound {
    pub fn addr(&self) -> SocketAddr {
        self.app.local
    }

    /// Serves until `shutdown` completes, with the run file in place meanwhile.
    pub async fn serve(self, shutdown: impl Future<Output = ()>) -> Result<(), InstanceError> {
        let run = RunFile::new(self.app.local, self.app.config.clone());
        runfile::write(&self.run_path, &run)?;

        server::serve(self.listener, self.app, shutdown).await;
        runfile::remove_own(&self.run_path)?;
        Ok(())
    }
}

/// Claims `config` and binds its server: on `listen` when given, otherwise loopback on
/// the config's stable port. When another server holds the claim, waits for it to
/// answer and names it.
pub async fn bind(
    config: &Config,
    run_dir: &Path,
    listen: Option<SocketAddr>,
    client: Client,
) -> Result<Bound, InstanceError> {
    let key = config.origin.key();
    let claim = match runfile::claim(run_dir, &key) {
        Ok(claim) => claim,
        Err(RunFileError::Claimed) => return Err(holder(run_dir, &key, &client).await),
        Err(e) => return Err(e.into()),
    };
    let stable = SocketAddr::new(Ipv4Addr::LOCALHOST.into(), runfile::stable_port(&key));
    let wanted = listen.unwrap_or(stable);
    let bind_error = |source| InstanceError::Bind {
        addr: wanted,
        source,
    };

    let listener = TcpListener::bind(wanted).await.map_err(bind_error)?;
    let local = listener.local_addr().map_err(bind_error)?;
    let layers: Arc<[Layer]> = config.layers.iter().map(Layer::new).collect();
    let cargo = Cargo::new(client, layers.clone(), config.source.as_ref());

    let app = Arc::new(App {
        cargo,
        layers,
        config: key.clone(),
        local,
    });
    Ok(Bound {
        listener,
        app,
        run_path: runfile::path(run_dir, &key),
        _claim: claim,
    })
}

/// The error naming the server that holds `key`'s claim, once it answers.
async fn holder(run_dir: &Path, key: &str, client: &Client) -> InstanceError {
    for _ in 0..CHECKS {
        if let Ok(run) = find_live(run_dir, key, client).await {
            return InstanceError::AlreadyRunning {
                config: key.to_string(),
                address: run.address,
            };
        }
        tokio::time::sleep(CHECK_EVERY).await;
    }

    InstanceError::ClaimedSilent {
        config: key.to_string(),
    }
}

/// The live server for `config` of this kagami version, started in the background
/// first when none runs (`docs/spec/cli.md`, "Which server `kagami run` uses").
pub async fn ensure(
    config: &Config,
    run_dir: &Path,
    listen: Option<SocketAddr>,
    client: &Client,
) -> Result<(RunFile, Found), InstanceError> {
    let key = config.origin.key();
    match find_live(run_dir, &key, client).await {
        Ok(run) => return same_version(run).map(|run| (run, Found::Running)),
        Err(InstanceError::NotRunning { .. }) => {}
        Err(e) => return Err(e),
    }

    let log = runfile::log_path(run_dir, &key);
    let mut child = spawn_server(&config.origin, listen, run_dir, &log)?;
    for _ in 0..CHECKS {
        tokio::time::sleep(CHECK_EVERY).await;
        // A child that exited lost the claim to a server that already answers, or failed.
        let exited = child
            .try_wait()
            .map_err(|source| InstanceError::Io {
                path: log.clone(),
                source,
            })?
            .is_some();
        let found = match exited {
            true => Found::Running,
            false => Found::Started,
        };
        match find_live(run_dir, &key, client).await {
            Ok(run) => return same_version(run).map(|run| (run, found)),
            Err(InstanceError::NotRunning { .. }) if exited => break,
            Err(InstanceError::NotRunning { .. }) => {}
            Err(e) => return Err(e),
        }
    }

    Err(InstanceError::StartFailed { log })
}

fn same_version(run: RunFile) -> Result<RunFile, InstanceError> {
    match run.version == VERSION {
        true => Ok(run),
        false => Err(InstanceError::VersionMismatch {
            server: run.version,
            client: VERSION.to_string(),
        }),
    }
}

/// Starts `kagami serve` detached from this terminal, its output going to `log`.
fn spawn_server(
    origin: &Origin,
    listen: Option<SocketAddr>,
    run_dir: &Path,
    log: &Path,
) -> Result<Child, InstanceError> {
    let io = |path: &Path| {
        let path = path.to_path_buf();
        move |source| InstanceError::Io { path, source }
    };
    fs::create_dir_all(run_dir).map_err(io(run_dir))?;
    let out = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .map_err(io(log))?;
    let err = out.try_clone().map_err(io(log))?;
    let exe = std::env::current_exe().map_err(InstanceError::Spawn)?;

    let mut command = Command::new(exe);
    if let Origin::File(path) = origin {
        command.arg("--config").arg(path);
    }
    command.arg("serve");
    if let Some(addr) = listen {
        command.arg("--listen").arg(addr.to_string());
    }
    command.stdin(Stdio::null()).stdout(out).stderr(err);
    detach(&mut command);

    command.spawn().map_err(InstanceError::Spawn)
}

/// Its own process group, so the terminal's Ctrl-C reaches only the foreground job.
fn detach(command: &mut Command) {
    use std::os::unix::process::CommandExt;

    command.process_group(0);
}

/// The run file of the live server for `key`: its process runs and it answers as
/// itself. A run file that fails either check counts as no server.
pub async fn find_live(
    run_dir: &Path,
    key: &str,
    client: &Client,
) -> Result<RunFile, InstanceError> {
    let not_running = || InstanceError::NotRunning {
        config: key.to_string(),
    };
    let run = match runfile::read(&runfile::path(run_dir, key)) {
        Ok(run) => run,
        Err(RunFileError::Missing) => return Err(not_running()),
        Err(e) => return Err(e.into()),
    };

    match is_live(&run, client).await {
        true => Ok(run),
        false => Err(not_running()),
    }
}

pub async fn is_live(run: &RunFile, client: &Client) -> bool {
    if !process::is_alive(run.pid) {
        return false;
    }

    probe(run, client)
        .await
        .is_ok_and(|status| status.pid == run.pid)
}

/// Asks a server for its status.
pub async fn probe(run: &RunFile, client: &Client) -> Result<Status, InstanceError> {
    let url = Url::parse(&format!("http://{}{STATUS_PATH}", run.address)).map_err(|_| {
        InstanceError::NotRunning {
            config: run.config.clone(),
        }
    })?;
    let body = client.get(url).await?;

    serde_json::from_slice(&body).map_err(|_| InstanceError::NotRunning {
        config: run.config.clone(),
    })
}
