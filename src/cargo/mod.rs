//! Cargo's sparse registry protocol under `/cargo/` (`docs/spec/ecosystems.md`).
//!
//! Kagami's own `config.json` points cargo's downloads at
//! `/cargo/dl/{crate}/{version}/{sha256-checksum}`, so every download names the checksum
//! that keys it, and a layer only ever holds bytes that match their key.

mod dl;
mod index;
mod replacement;
mod route;

use std::path::PathBuf;
use std::sync::Arc;

use bytes::Bytes;
use http::StatusCode;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use tokio::sync::OnceCell;

pub use replacement::{inject, write_replacement};

use crate::checksum::Checksum;
use crate::config::{Source, Upstream};
use crate::layer::{LayerError, LocalStore};
use crate::reply::{self, Response};
use crate::upstream::{Client, UpstreamError};
use index::{IndexCache, IndexFile};
use route::Route;

#[derive(Debug, thiserror::Error)]
pub enum CargoError {
    #[error("not found in any upstream")]
    NotFound,
    #[error(transparent)]
    Upstream(#[from] UpstreamError),
    #[error("{url}: config.json is not valid: {source}")]
    BadConfig { url: Url, source: serde_json::Error },
    #[error("{url}: config.json has no `dl`")]
    NoDl { url: Url },
    #[error("{url}: not a valid download URL")]
    BadDl { url: String },
    #[error("{url}: the artifact does not match checksum {checksum}")]
    Mismatch { url: Url, checksum: String },
    #[error("layer `{name}`: {source}")]
    Layer { name: String, source: LayerError },
    #[error("a layer task stopped: {0}")]
    Task(#[from] tokio::task::JoinError),
    #[error("{}: {source}", path.display())]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{}: {source}", path.display())]
    Toml {
        path: PathBuf,
        source: toml_edit::TomlError,
    },
    #[error("{}: `{key}` is not a table", path.display())]
    NotATable { path: PathBuf, key: String },
}

impl CargoError {
    fn reply(&self) -> Response {
        let status = match self {
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Layer { .. }
            | Self::Task(_)
            | Self::Io { .. }
            | Self::Toml { .. }
            | Self::NotATable { .. } => StatusCode::INTERNAL_SERVER_ERROR,
            Self::Upstream(_)
            | Self::BadConfig { .. }
            | Self::NoDl { .. }
            | Self::BadDl { .. }
            | Self::Mismatch { .. } => StatusCode::BAD_GATEWAY,
        };

        reply::error(status, self.to_string())
    }
}

pub struct Cargo {
    client: Client,
    layers: Arc<[LocalStore]>,
    upstreams: Vec<UpstreamState>,
    index: IndexCache,
}

struct UpstreamState {
    upstream: Upstream,
    /// The upstream's own `dl` template, read from its `config.json` once.
    dl: OnceCell<String>,
}

impl UpstreamState {
    fn new(upstream: &Upstream) -> Self {
        Self {
            upstream: upstream.clone(),
            dl: OnceCell::new(),
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct ConfigJson {
    dl: String,
}

impl Cargo {
    pub fn new(client: Client, layers: Arc<[LocalStore]>, source: Option<&Source>) -> Self {
        let upstreams = source.map_or_else(Vec::new, |s| {
            s.cargo.iter().map(UpstreamState::new).collect()
        });

        Self {
            client,
            layers,
            upstreams,
            index: IndexCache::default(),
        }
    }

    /// Answers a request for `/cargo/<rest>`. `base` is the scheme and authority the
    /// tool reached kagami at, for the download URLs in `config.json`.
    pub async fn handle(&self, rest: &str, base: &str, if_none_match: Option<&str>) -> Response {
        let Some(route) = route::parse(rest) else {
            return reply::error(StatusCode::NOT_FOUND, "not a cargo registry path");
        };

        let result = match route {
            Route::Config => Ok(config_json(base)),
            Route::Index(path) => self.index_file(path, if_none_match).await,
            Route::Download {
                name,
                version,
                checksum,
            } => self.download(name, version, checksum).await,
        };
        result.unwrap_or_else(|e| e.reply())
    }

    async fn index_file(
        &self,
        path: &str,
        if_none_match: Option<&str>,
    ) -> Result<Response, CargoError> {
        let file = self.index.get(path, || self.fetch_index(path)).await?;
        let IndexFile::Found { body, etag } = file else {
            return Err(CargoError::NotFound);
        };

        match if_none_match.is_some_and(|header| etag_matches(header, &etag)) {
            true => Ok(reply::not_modified(&etag)),
            false => Ok(reply::ok_tagged(reply::TEXT, &etag, body)),
        }
    }

    /// Tries each upstream in order, moving on after a not-found or an error
    /// (`docs/spec/config.md`, "Upstreams").
    async fn fetch_index(&self, path: &str) -> Result<IndexFile, CargoError> {
        let mut failure = None;
        for state in &self.upstreams {
            let url = state
                .upstream
                .url
                .join(path)
                .expect("admitted index paths are relative URLs");
            match self.client.get(url).await {
                Ok(body) => return Ok(IndexFile::found(body)),
                Err(UpstreamError::NotFound) => {}
                Err(e) => failure = Some(e),
            }
        }

        failure.map_or(Ok(IndexFile::Missing), |e| Err(e.into()))
    }

    async fn download(
        &self,
        name: &str,
        version: &str,
        checksum: Checksum,
    ) -> Result<Response, CargoError> {
        for (depth, layer) in self.layers.iter().enumerate() {
            match read_layer(layer.clone(), checksum.clone()).await {
                Ok(data) => {
                    store_in(&self.layers[..depth], &checksum, &data).await;
                    return Ok(reply::ok(reply::BINARY, data));
                }
                Err(CargoError::Layer {
                    source: LayerError::Miss,
                    ..
                }) => {}
                Err(e) => return Err(e),
            }
        }

        let data = self.fetch_artifact(name, version, &checksum).await?;
        store_in(&self.layers, &checksum, &data).await;
        Ok(reply::ok(reply::BINARY, data))
    }

    async fn fetch_artifact(
        &self,
        name: &str,
        version: &str,
        checksum: &Checksum,
    ) -> Result<Bytes, CargoError> {
        let mut failure = None;
        for state in &self.upstreams {
            match self.fetch_from(state, name, version, checksum).await {
                Ok(data) => return Ok(data),
                Err(CargoError::Upstream(UpstreamError::NotFound)) => {}
                Err(e) => failure = Some(e),
            }
        }

        Err(failure.unwrap_or(CargoError::NotFound))
    }

    async fn fetch_from(
        &self,
        state: &UpstreamState,
        name: &str,
        version: &str,
        checksum: &Checksum,
    ) -> Result<Bytes, CargoError> {
        let template = state
            .dl
            .get_or_try_init(|| self.fetch_dl(&state.upstream))
            .await?;
        let text = dl::expand(template, name, version, checksum);
        let url = Url::parse(&text).map_err(|_| CargoError::BadDl { url: text })?;

        let data = self.client.get(url.clone()).await?;
        if Checksum::compute(&data) != *checksum {
            return Err(CargoError::Mismatch {
                url,
                checksum: checksum.as_str().to_string(),
            });
        }
        Ok(data)
    }

    async fn fetch_dl(&self, upstream: &Upstream) -> Result<String, CargoError> {
        let url = upstream
            .url
            .join("config.json")
            .expect("config.json is a relative URL");
        let body = self.client.get(url.clone()).await?;

        let config: ConfigJson =
            serde_json::from_slice(&body).map_err(|source| CargoError::BadConfig {
                url: url.clone(),
                source,
            })?;
        match config.dl.is_empty() {
            true => Err(CargoError::NoDl { url }),
            false => Ok(config.dl),
        }
    }
}

fn config_json(base: &str) -> Response {
    let config = ConfigJson {
        dl: format!("{base}/cargo/dl/{{crate}}/{{version}}/{{sha256-checksum}}"),
    };
    let body = serde_json::to_vec(&config).expect("config.json always serializes");

    reply::ok(reply::JSON, body)
}

fn etag_matches(header: &str, etag: &str) -> bool {
    header
        .split(',')
        .map(str::trim)
        .any(|tag| tag == etag || tag == "*")
}

async fn read_layer(layer: LocalStore, checksum: Checksum) -> Result<Bytes, CargoError> {
    let name = layer.name().to_string();
    let read = tokio::task::spawn_blocking(move || layer.read(&checksum)).await?;

    read.map(Bytes::from)
        .map_err(|source| CargoError::Layer { name, source })
}

/// Offers the artifact to each layer. A layer that cannot store it leaves the request
/// served from the bytes in hand; the failure is reported, not fatal.
async fn store_in(layers: &[LocalStore], checksum: &Checksum, data: &Bytes) {
    for layer in layers {
        let (store, sum, bytes) = (layer.clone(), checksum.clone(), data.clone());
        let stored = tokio::task::spawn_blocking(move || store.store(&sum, &bytes)).await;
        match stored {
            Ok(Ok(_)) => {}
            Ok(Err(e)) => eprintln!("kagami: layer `{}`: not stored: {e}", layer.name()),
            Err(e) => eprintln!("kagami: layer `{}`: not stored: {e}", layer.name()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn etag_matches_any_listed_tag() {
        assert!(etag_matches("\"a\", \"b\"", "\"b\""));
        assert!(etag_matches("*", "\"b\""));
        assert!(!etag_matches("\"a\"", "\"b\""));
    }
}
