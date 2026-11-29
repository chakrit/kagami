//! Index files, fetched from upstream once per server process and reused for the rest of
//! it (`docs/spec/caching.md`, "Two cache classes"). Concurrent first requests for one
//! file share a single fetch; a failed fetch is not kept, so the next request retries.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use tokio::sync::OnceCell;

use crate::checksum::Checksum;

#[derive(Debug, Clone)]
pub enum IndexFile {
    Found {
        body: Bytes,
        etag: String,
    },
    /// Every upstream answered not found.
    Missing,
}

impl IndexFile {
    pub fn found(body: Bytes) -> Self {
        let etag = format!("\"{}\"", Checksum::compute(&body).as_str());

        Self::Found { body, etag }
    }
}

#[derive(Debug, Default)]
pub struct IndexCache {
    files: Mutex<HashMap<String, Arc<OnceCell<IndexFile>>>>,
}

impl IndexCache {
    pub async fn get<E, F, Fut>(&self, path: &str, fetch: F) -> Result<IndexFile, E>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<IndexFile, E>>,
    {
        let cell = {
            let mut files = self
                .files
                .lock()
                .expect("no thread panics holding the index map");
            files.entry(path.to_string()).or_default().clone()
        };

        cell.get_or_try_init(fetch).await.cloned()
    }
}
