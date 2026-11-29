//! The usage record of a local layer and the git-style lock that guards it
//! (`docs/spec/caching.md`, "Size limit"): `usage.lock` is created exclusively, written
//! with the new record, then renamed over `usage`, so every process sharing the
//! directory sees one consistent total.

use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::LayerError;
use crate::process;

const RECORD: &str = "usage";
const LOCK: &str = "usage.lock";

/// A holder keeps the lock for one read and one small write, so a lock held across
/// this many waits belongs to a stuck process, which the error names.
const ATTEMPTS: u32 = 200;
const WAIT: Duration = Duration::from_millis(10);

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Record {
    used: u64,
    pid: u32,
    started: u64,
}

/// The lock on a layer's usage record; dropping it without [`UsageLock::commit`] leaves
/// the record as it was.
pub struct UsageLock {
    root: PathBuf,
    file: File,
    committed: bool,
}

impl UsageLock {
    pub fn acquire(root: &Path) -> Result<Self, LayerError> {
        let path = root.join(LOCK);
        for _ in 0..ATTEMPTS {
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => return Self::hold(root, file),
                Err(e) if e.kind() == ErrorKind::AlreadyExists => break_if_abandoned(&path)?,
                Err(source) => return Err(LayerError::Io { path, source }),
            }
            std::thread::sleep(WAIT);
        }

        Err(LayerError::LockBusy { path })
    }

    fn hold(root: &Path, file: File) -> Result<Self, LayerError> {
        let mut lock = Self {
            root: root.to_path_buf(),
            file,
            committed: false,
        };
        let holder = Record {
            used: 0,
            pid: std::process::id(),
            started: now_secs(),
        };
        lock.write(&holder)?;

        Ok(lock)
    }

    /// The total the record holds. With no readable record, `count` supplies it from
    /// the files themselves.
    pub fn used(&self, count: impl FnOnce() -> Result<u64, LayerError>) -> Result<u64, LayerError> {
        let path = self.root.join(RECORD);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => return count(),
            Err(source) => return Err(LayerError::Io { path, source }),
        };

        match serde_json::from_slice::<Record>(&bytes) {
            Ok(record) => Ok(record.used),
            Err(_) => count(),
        }
    }

    pub fn commit(mut self, used: u64) -> Result<(), LayerError> {
        let record = Record {
            used,
            pid: std::process::id(),
            started: now_secs(),
        };
        self.file
            .set_len(0)
            .map_err(|source| self.io(LOCK, source))?;
        self.write(&record)?;

        fs::rename(self.root.join(LOCK), self.root.join(RECORD))
            .map_err(|source| self.io(RECORD, source))?;
        self.committed = true;
        Ok(())
    }

    fn write(&mut self, record: &Record) -> Result<(), LayerError> {
        let bytes = serde_json::to_vec(record).expect("the usage record always serializes");

        self.file
            .write_all(&bytes)
            .and_then(|()| self.file.sync_data())
            .map_err(|source| self.io(LOCK, source))
    }

    fn io(&self, name: &str, source: std::io::Error) -> LayerError {
        LayerError::Io {
            path: self.root.join(name),
            source,
        }
    }
}

impl Drop for UsageLock {
    fn drop(&mut self) {
        if !self.committed {
            // The record is untouched; a leftover lock file would be broken by the next
            // process once this one is gone, so a failed removal loses nothing.
            let _ = fs::remove_file(self.root.join(LOCK));
        }
    }
}

/// Removes a lock whose holder process is gone. A lock still being written has no
/// readable holder yet and counts as held.
fn break_if_abandoned(path: &Path) -> Result<(), LayerError> {
    let Ok(bytes) = fs::read(path) else {
        return Ok(());
    };
    let Ok(holder) = serde_json::from_slice::<Record>(&bytes) else {
        return Ok(());
    };
    if holder.pid == 0 || process::is_alive(holder.pid) {
        return Ok(());
    }
    // Another process may have broken the same lock and taken a new one meanwhile; only
    // the abandoned lock, byte for byte, is removed.
    if fs::read(path).ok().as_deref() != Some(bytes.as_slice()) {
        return Ok(());
    }

    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        Err(source) => Err(LayerError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}
