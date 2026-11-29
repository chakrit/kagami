//! Cache layers (`docs/spec/caching.md`): memory and local so far. The source layer, the
//! end of the chain, is the `upstream` module.

mod local;
mod lock;
mod memory;

use std::path::PathBuf;

use bytes::Bytes;

use crate::checksum::Checksum;
use crate::config::{CacheKind, CacheLayer};
use local::LocalStore;
use memory::MemoryStore;

#[derive(Debug, thiserror::Error)]
pub enum LayerError {
    #[error("artifact not in this layer")]
    Miss,
    #[error("{}: {source}", path.display())]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{}: held by another process for too long; remove it if no kagami is running", path.display())]
    LockBusy { path: PathBuf },
}

/// What happened to an artifact offered to a layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stored {
    Written,
    AlreadyPresent,
    /// Larger than `max_size`: passed through, never stored.
    TooLarge,
    /// No room even after eviction (or with eviction off in `full` mode).
    NoRoom,
}

/// One cache layer of the chain, whatever its kind.
#[derive(Debug, Clone)]
pub struct Layer {
    name: String,
    max_size: u64,
    store: Store,
}

#[derive(Debug, Clone)]
enum Store {
    Memory(MemoryStore),
    Local(LocalStore),
}

impl Layer {
    pub fn new(config: &CacheLayer) -> Self {
        let store = match &config.kind {
            CacheKind::Memory => Store::Memory(MemoryStore::new(config.mode, config.max_size)),
            CacheKind::Local { path } => {
                Store::Local(LocalStore::new(path.clone(), config.mode, config.max_size))
            }
        };

        Self {
            name: config.name.clone(),
            max_size: config.max_size,
            store,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn max_size(&self) -> u64 {
        self.max_size
    }

    /// Blocks on disk for a local layer; call it off the async runtime.
    pub fn read(&self, sum: &Checksum) -> Result<Bytes, LayerError> {
        match &self.store {
            Store::Memory(store) => store.read(sum),
            Store::Local(store) => store.read(sum).map(Bytes::from),
        }
    }

    /// Blocks on disk for a local layer; call it off the async runtime.
    pub fn store(&self, sum: &Checksum, data: &Bytes) -> Result<Stored, LayerError> {
        match &self.store {
            Store::Memory(store) => Ok(store.store(sum, data)),
            Store::Local(store) => store.store(sum, data),
        }
    }

    pub fn used(&self) -> Result<u64, LayerError> {
        match &self.store {
            Store::Memory(store) => Ok(store.used()),
            Store::Local(store) => store.used(),
        }
    }
}
