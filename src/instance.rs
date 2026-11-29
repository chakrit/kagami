//! A server for one config: binding it, running it with its run file, and finding one
//! that already runs (`docs/spec/cli.md`, "Server lifecycle").

use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use reqwest::Url;
use tokio::net::TcpListener;

use crate::cargo::Cargo;
use crate::config::Config;
use crate::layer::LocalStore;
use crate::process;
use crate::runfile::{self, RunFile, RunFileError};
use crate::server::{self, App, STATUS_PATH, Status};
use crate::upstream::{Client, UpstreamError};

#[derive(Debug, thiserror::Error)]
pub enum InstanceError {
    #[error("no kagami server is running for {config}")]
    NotRunning { config: String },
    #[error("cannot listen on {addr}: {source}; pass --listen <addr:port> to pick another")]
    Bind {
        addr: SocketAddr,
        source: std::io::Error,
    },
    #[error(transparent)]
    RunFile(#[from] RunFileError),
    #[error(transparent)]
    Upstream(#[from] UpstreamError),
}

/// A bound listener and the app it will serve.
pub struct Bound {
    listener: TcpListener,
    app: Arc<App>,
    run_path: PathBuf,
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

/// Binds the server for `config`: on `listen` when given, otherwise loopback on the
/// config's stable port.
pub async fn bind(
    config: &Config,
    run_dir: &Path,
    listen: Option<SocketAddr>,
    client: Client,
) -> Result<Bound, InstanceError> {
    let key = config.origin.key();
    let stable = SocketAddr::new(Ipv4Addr::LOCALHOST.into(), runfile::stable_port(&key));
    let wanted = listen.unwrap_or(stable);
    let bind_error = |source| InstanceError::Bind {
        addr: wanted,
        source,
    };

    let listener = TcpListener::bind(wanted).await.map_err(bind_error)?;
    let local = listener.local_addr().map_err(bind_error)?;
    let layers: Arc<[LocalStore]> = config.layers.iter().map(LocalStore::new).collect();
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
    })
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
