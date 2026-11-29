//! The HTTP server: HTTP/1.1 and HTTP/2 with prior knowledge on one plain port, told
//! apart per connection (`docs/spec/server.md`), routing each ecosystem by its path
//! prefix (`docs/spec/ecosystems.md`).

use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;

use http::uri::Authority;
use http::{Method, Request, StatusCode, header};
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::server::conn::auto;
use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;

use crate::cargo::Cargo;
use crate::layer::LocalStore;
use crate::reply::{self, Response};

/// Answers with the server's identity and layer sizes, for `kagami start` to see the
/// server is up and for `kagami status`.
pub const STATUS_PATH: &str = "/_kagami/status";

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Status {
    pub pid: u32,
    pub config: String,
    pub layers: Vec<LayerStatus>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LayerStatus {
    pub name: String,
    pub used: u64,
    pub max_size: u64,
}

pub struct App {
    pub cargo: Cargo,
    pub layers: Arc<[LocalStore]>,
    /// The config key the server runs with, as the run file records it.
    pub config: String,
    /// The bound address, for requests that name no host.
    pub local: SocketAddr,
}

/// Accepts connections until `shutdown` completes. Each connection runs on its own task.
pub async fn serve(listener: TcpListener, app: Arc<App>, shutdown: impl Future<Output = ()>) {
    let accepting = tokio::spawn(accept(listener, app));

    shutdown.await;
    accepting.abort();
}

async fn accept(listener: TcpListener, app: Arc<App>) {
    loop {
        let stream = match listener.accept().await {
            Ok((stream, _)) => stream,
            Err(e) => {
                eprintln!("kagami: accept failed: {e}");
                continue;
            }
        };

        let app = app.clone();
        tokio::spawn(async move {
            let service = service_fn(move |request| handle(app.clone(), request));
            let served = auto::Builder::new(TokioExecutor::new())
                .serve_connection(TokioIo::new(stream), service)
                .await;
            if let Err(e) = served {
                eprintln!("kagami: connection ended: {e}");
            }
        });
    }
}

async fn handle(app: Arc<App>, request: Request<Incoming>) -> Result<Response, Infallible> {
    if request.method() != Method::GET {
        return Ok(reply::error(
            StatusCode::METHOD_NOT_ALLOWED,
            "kagami serves GET only",
        ));
    }

    let path = request.uri().path();
    let base = format!(
        "http://{}",
        authority(&request).unwrap_or_else(|| app.local.to_string())
    );
    let if_none_match = request
        .headers()
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok());

    let response = match path.strip_prefix("/cargo/") {
        Some(rest) => app.cargo.handle(rest, &base, if_none_match).await,
        None if path == STATUS_PATH => status(&app).await,
        None => reply::error(StatusCode::NOT_FOUND, "no such registry path"),
    };
    Ok(response)
}

/// The host the tool used to reach kagami: the request's authority for HTTP/2, the
/// `Host` header for HTTP/1.1. Only a plain `host[:port]` is admitted.
fn authority(request: &Request<Incoming>) -> Option<String> {
    let from_uri = request.uri().authority().map(|a| a.as_str().to_string());
    let from_header = request
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let given = from_uri.or(from_header)?;

    given
        .parse::<Authority>()
        .ok()
        .filter(|a| !a.as_str().contains('@'))
        .map(|a| a.to_string())
}

async fn status(app: &App) -> Response {
    let layers = app.layers.clone();
    let sizes = tokio::task::spawn_blocking(move || {
        layers
            .iter()
            .map(|layer| {
                let used = layer.used()?;
                Ok(LayerStatus {
                    name: layer.name().to_string(),
                    used,
                    max_size: layer.max_size(),
                })
            })
            .collect::<Result<Vec<_>, crate::layer::LayerError>>()
    })
    .await;

    match sizes {
        Ok(Ok(layers)) => {
            let status = Status {
                pid: std::process::id(),
                config: app.config.clone(),
                layers,
            };
            reply::ok(
                reply::JSON,
                serde_json::to_vec(&status).expect("status always serializes"),
            )
        }
        Ok(Err(e)) => reply::error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        Err(e) => reply::error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}
