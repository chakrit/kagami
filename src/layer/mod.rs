//! Cache layers (`docs/spec/caching.md`). Only the local layer exists so far; the source
//! layer, the end of the chain, is the `upstream` module.

mod local;
mod lock;

use std::path::PathBuf;

pub use local::LocalStore;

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
