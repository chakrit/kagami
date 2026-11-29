//! The local layer: artifacts on disk under their checksum, held within a hard
//! `max_size` (`docs/spec/caching.md`, "Size limit"). Each write sizes first, makes
//! room, reserves the space in the usage record, and only then writes the file, so the
//! layer cannot pass its limit.

use std::fs::{self, File};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::LayerError;
use super::lock::UsageLock;
use crate::checksum::Checksum;
use crate::config::{LocalLayer, Mode};

const ARTIFACTS: &str = "sha256";
const TEMP: &str = "tmp";

/// What happened to an artifact offered to the layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stored {
    Written,
    AlreadyPresent,
    /// Larger than `max_size`: passed through, never stored.
    TooLarge,
    /// No room even after eviction (or with eviction off in `full` mode).
    NoRoom,
}

#[derive(Debug, Clone)]
pub struct LocalStore {
    name: String,
    root: PathBuf,
    mode: Mode,
    max_size: u64,
}

impl LocalStore {
    pub fn new(config: &LocalLayer) -> Self {
        Self {
            name: config.name.clone(),
            root: config.path.clone(),
            mode: config.mode,
            max_size: config.max_size,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn max_size(&self) -> u64 {
        self.max_size
    }

    /// Reads an artifact and marks it recently used. A copy whose bytes no longer match
    /// its checksum is removed and reported as a miss.
    pub fn read(&self, sum: &Checksum) -> Result<Vec<u8>, LayerError> {
        let path = self.artifact_path(sum);
        let data = match fs::read(&path) {
            Ok(data) => data,
            Err(e) if e.kind() == ErrorKind::NotFound => return Err(LayerError::Miss),
            Err(source) => return Err(LayerError::Io { path, source }),
        };

        if Checksum::compute(&data) != *sum {
            self.remove_corrupt(&path, data.len() as u64)?;
            return Err(LayerError::Miss);
        }
        touch(&path)?;
        Ok(data)
    }

    pub fn store(&self, sum: &Checksum, data: &[u8]) -> Result<Stored, LayerError> {
        let path = self.artifact_path(sum);
        let size = data.len() as u64;
        if path.exists() {
            return Ok(Stored::AlreadyPresent);
        }
        if size > self.max_size {
            return Ok(Stored::TooLarge);
        }

        let parent = path.parent().expect("artifact paths have a parent");
        create_dirs(&[parent, &self.root.join(TEMP)])?;
        if !self.reserve(size)? {
            return Ok(Stored::NoRoom);
        }
        let written = self.write(&path, data);
        if written.is_err() {
            self.release(size)?;
        }

        written.map(|()| Stored::Written)
    }

    /// The bytes the layer holds, from its usage record.
    pub fn used(&self) -> Result<u64, LayerError> {
        create_dirs(&[&self.root])?;
        let lock = UsageLock::acquire(&self.root)?;

        lock.used(|| self.count())
    }

    // -- space accounting, each step under the usage lock --

    /// Adds `size` to the record, evicting first when the mode allows; false when the
    /// space cannot be found.
    fn reserve(&self, size: u64) -> Result<bool, LayerError> {
        let lock = UsageLock::acquire(&self.root)?;
        let used = lock.used(|| self.count())?;
        let over = (used + size).saturating_sub(self.max_size);

        let freed = match (over, self.mode) {
            (0, _) => 0,
            (_, Mode::Full) => return Ok(false),
            (_, Mode::Lru) => self.evict(over)?,
        };
        let remaining = used.saturating_sub(freed);
        if remaining + size > self.max_size {
            lock.commit(remaining)?;
            return Ok(false);
        }

        lock.commit(remaining + size)?;
        Ok(true)
    }

    fn release(&self, size: u64) -> Result<(), LayerError> {
        let lock = UsageLock::acquire(&self.root)?;
        let used = lock.used(|| self.count())?;

        lock.commit(used.saturating_sub(size))
    }

    fn remove_corrupt(&self, path: &Path, size: u64) -> Result<(), LayerError> {
        fs::remove_file(path).map_err(|source| LayerError::Io {
            path: path.to_path_buf(),
            source,
        })?;

        self.release(size)
    }

    /// Deletes least recently used artifacts until at least `need` bytes are freed, or
    /// none are left. Returns the bytes freed.
    fn evict(&self, need: u64) -> Result<u64, LayerError> {
        let mut entries = self.entries()?;
        entries.sort_by_key(|entry| entry.used_at);

        let mut freed = 0;
        for entry in entries {
            if freed >= need {
                break;
            }
            match fs::remove_file(&entry.path) {
                Ok(()) => freed += entry.size,
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(source) => {
                    return Err(LayerError::Io {
                        path: entry.path,
                        source,
                    });
                }
            }
        }

        Ok(freed)
    }

    fn count(&self) -> Result<u64, LayerError> {
        Ok(self.entries()?.iter().map(|entry| entry.size).sum())
    }

    // -- files --

    fn artifact_path(&self, sum: &Checksum) -> PathBuf {
        let text = sum.as_str();

        self.root.join(ARTIFACTS).join(&text[..2]).join(text)
    }

    /// Writes to a temp file in the layer, then renames it into place, so a reader never
    /// sees a partial artifact.
    fn write(&self, path: &Path, data: &[u8]) -> Result<(), LayerError> {
        let io = |source| LayerError::Io {
            path: path.to_path_buf(),
            source,
        };
        let mut temp = tempfile::NamedTempFile::new_in(self.root.join(TEMP)).map_err(io)?;

        temp.write_all(data).map_err(io)?;
        temp.persist(path).map_err(|e| io(e.error))?;
        Ok(())
    }

    fn entries(&self) -> Result<Vec<Entry>, LayerError> {
        let base = self.root.join(ARTIFACTS);
        let shards = match read_dir(&base) {
            Err(LayerError::Io { source, .. }) if source.kind() == ErrorKind::NotFound => {
                return Ok(Vec::new());
            }
            other => other?,
        };

        let per_shard = shards
            .iter()
            .map(|shard| read_dir(shard))
            .collect::<Result<Vec<_>, _>>()?;
        per_shard.into_iter().flatten().map(Entry::read).collect()
    }
}

struct Entry {
    path: PathBuf,
    size: u64,
    used_at: SystemTime,
}

impl Entry {
    fn read(path: PathBuf) -> Result<Self, LayerError> {
        let meta = fs::metadata(&path).map_err(|source| LayerError::Io {
            path: path.clone(),
            source,
        })?;
        let used_at = meta.modified().map_err(|source| LayerError::Io {
            path: path.clone(),
            source,
        })?;

        Ok(Self {
            path,
            size: meta.len(),
            used_at,
        })
    }
}

fn read_dir(dir: &Path) -> Result<Vec<PathBuf>, LayerError> {
    let io = |source| LayerError::Io {
        path: dir.to_path_buf(),
        source,
    };

    fs::read_dir(dir)
        .map_err(io)?
        .map(|entry| entry.map(|e| e.path()).map_err(io))
        .collect()
}

fn create_dirs(dirs: &[&Path]) -> Result<(), LayerError> {
    dirs.iter().try_for_each(|dir| {
        fs::create_dir_all(dir).map_err(|source| LayerError::Io {
            path: dir.to_path_buf(),
            source,
        })
    })
}

/// Marks a hit for LRU eviction by its modification time.
fn touch(path: &Path) -> Result<(), LayerError> {
    let io = |source| LayerError::Io {
        path: path.to_path_buf(),
        source,
    };

    File::options()
        .write(true)
        .open(path)
        .and_then(|f| f.set_modified(SystemTime::now()))
        .map_err(io)
}
