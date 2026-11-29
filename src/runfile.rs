//! Run files: how commands find the server running for their config
//! (`docs/spec/cli.md`, "Run file"). One file per config key, written when a server
//! starts and removed when it stops, beside the lock file that claims the config.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Stable ports come from this block, below the ephemeral ranges of Linux (32768+) and
/// macOS (49152+), so an OS-assigned port seldom holds one.
const PORT_BASE: u16 = 20000;
const PORT_SPAN: u16 = 10000;

#[derive(Debug, thiserror::Error)]
pub enum RunFileError {
    #[error("no run file")]
    Missing,
    #[error("another server holds the claim")]
    Claimed,
    #[error("{}: {source}", path.display())]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{}: not a kagami run file: {source}", path.display())]
    Parse {
        path: PathBuf,
        source: serde_json::Error,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RunFile {
    pub address: String,
    pub pid: u32,
    /// The config key ([`crate::config::Origin::key`]).
    pub config: String,
    /// Seconds since the Unix epoch.
    pub started: u64,
    /// The kagami version the server runs.
    pub version: String,
}

impl RunFile {
    pub fn new(address: SocketAddr, config: String) -> Self {
        let started = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);

        Self {
            address: address.to_string(),
            pid: std::process::id(),
            config,
            started,
            version: env!("CARGO_PKG_VERSION").to_string(),
        }
    }

    pub fn socket_addr(&self) -> Option<SocketAddr> {
        self.address.parse().ok()
    }
}

/// The same port for a config on every run, because cargo names its local registry
/// cache after the registry URL, port included (`docs/spec/cli.md`, "Run file").
pub fn stable_port(key: &str) -> u16 {
    let digest = Sha256::digest(key.as_bytes());
    let number = u16::from_be_bytes([digest[0], digest[1]]);

    PORT_BASE + number % PORT_SPAN
}

pub fn path(run_dir: &Path, key: &str) -> PathBuf {
    let digest = format!("{:x}", Sha256::digest(key.as_bytes()));

    run_dir.join(format!("{}.json", &digest[..16]))
}

/// Held by the one server of a config for its whole life (`docs/spec/cli.md`, "Run
/// file"). The operating system releases the lock when the process ends, however it ends.
pub struct Claim {
    _lock: File,
}

/// Claims the config for a server, or reports that another server holds it.
pub fn claim(run_dir: &Path, key: &str) -> Result<Claim, RunFileError> {
    let lock = path(run_dir, key).with_extension("lock");
    let io = |source| RunFileError::Io {
        path: lock.clone(),
        source,
    };

    fs::create_dir_all(run_dir).map_err(io)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock)
        .map_err(io)?;
    match file.try_lock() {
        Ok(()) => Ok(Claim { _lock: file }),
        Err(TryLockError::WouldBlock) => Err(RunFileError::Claimed),
        Err(TryLockError::Error(source)) => Err(io(source)),
    }
}

/// The log a background server writes, next to its run file.
pub fn log_path(run_dir: &Path, key: &str) -> PathBuf {
    path(run_dir, key).with_extension("log")
}

pub fn read(path: &Path) -> Result<RunFile, RunFileError> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Err(RunFileError::Missing),
        Err(source) => {
            return Err(RunFileError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };

    serde_json::from_slice(&bytes).map_err(|source| RunFileError::Parse {
        path: path.to_path_buf(),
        source,
    })
}

/// Every run file in the directory, unreadable ones skipped, with its path.
pub fn list(run_dir: &Path) -> Result<Vec<(PathBuf, RunFile)>, RunFileError> {
    let entries = match fs::read_dir(run_dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(RunFileError::Io {
                path: run_dir.to_path_buf(),
                source,
            });
        }
    };

    let paths = entries
        .map(|entry| entry.map(|e| e.path()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|source| RunFileError::Io {
            path: run_dir.to_path_buf(),
            source,
        })?;
    let runs = paths
        .into_iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .filter_map(|path| read(&path).ok().map(|run| (path, run)))
        .collect();
    Ok(runs)
}

pub fn write(path: &Path, run: &RunFile) -> Result<(), RunFileError> {
    let io = |source| RunFileError::Io {
        path: path.to_path_buf(),
        source,
    };
    let dir = path.parent().expect("run files live in the run directory");
    let bytes = serde_json::to_vec_pretty(run).expect("run files always serialize");

    fs::create_dir_all(dir).map_err(io)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(io)?;
    temp.write_all(&bytes).map_err(io)?;
    temp.persist(path).map_err(|e| io(e.error))?;
    Ok(())
}

/// Removes the run file only while it is still this process's own, so a server that
/// stops never removes the file of one that replaced it.
pub fn remove_own(path: &Path) -> Result<(), RunFileError> {
    match read(path) {
        Ok(run) if run.pid == std::process::id() => {}
        Ok(_) | Err(RunFileError::Missing) => return Ok(()),
        Err(e) => return Err(e),
    }

    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(source) => Err(RunFileError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_ports_stay_in_their_block() {
        let ports: Vec<u16> = ["defaults", "/a/kagami.toml", "/b/kagami.toml"]
            .iter()
            .map(|k| stable_port(k))
            .collect();

        assert!(
            ports
                .iter()
                .all(|p| (PORT_BASE..PORT_BASE + PORT_SPAN).contains(p))
        );
        assert_ne!(ports[1], ports[2]);
    }

    #[test]
    fn run_files_are_named_by_key() {
        let dir = Path::new("/run/kagami");

        assert_eq!(path(dir, "defaults"), path(dir, "defaults"));
        assert_ne!(path(dir, "defaults"), path(dir, "/a/kagami.toml"));
        assert_eq!(
            log_path(dir, "defaults")
                .extension()
                .and_then(|e| e.to_str()),
            Some("log")
        );
    }
}
