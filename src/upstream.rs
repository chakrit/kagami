//! Fetching from upstream registries over HTTP, HTTP/2 wherever the registry offers it
//! (`docs/spec/server.md`, "Toward upstreams").

use std::time::Duration;

use bytes::Bytes;
use reqwest::{StatusCode, Url};

/// A registry that is reachable answers the connect within this; past it, the next
/// mirror is tried.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// Longest silence allowed while a response streams in.
const READ_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, thiserror::Error)]
pub enum UpstreamError {
    #[error("not found upstream")]
    NotFound,
    #[error("{url}: upstream answered {status}")]
    Status { url: Url, status: StatusCode },
    #[error("{url}: {source}")]
    Request { url: Url, source: reqwest::Error },
    #[error("cannot build the HTTP client: {0}")]
    Client(reqwest::Error),
}

#[derive(Debug, Clone)]
pub struct Client {
    http: reqwest::Client,
}

impl Client {
    pub fn new() -> Result<Self, UpstreamError> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("kagami/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(READ_TIMEOUT)
            .build()
            .map_err(UpstreamError::Client)?;

        Ok(Self { http })
    }

    /// The body of a 200; 404, 410 and 451 are [`UpstreamError::NotFound`], as cargo
    /// reads them.
    pub async fn get(&self, url: Url) -> Result<Bytes, UpstreamError> {
        let request = |source| UpstreamError::Request {
            url: url.clone(),
            source,
        };
        let response = self.http.get(url.clone()).send().await.map_err(request)?;

        match response.status() {
            StatusCode::OK => response.bytes().await.map_err(request),
            StatusCode::NOT_FOUND
            | StatusCode::GONE
            | StatusCode::UNAVAILABLE_FOR_LEGAL_REASONS => Err(UpstreamError::NotFound),
            status => Err(UpstreamError::Status { url, status }),
        }
    }
}
