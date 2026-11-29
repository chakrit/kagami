//! The memory layer: artifacts held by one server process, within a hard `max_size`,
//! least recently used evicted first (`docs/spec/caching.md`, "Layer kinds").

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};

use bytes::Bytes;

use super::{LayerError, Stored};
use crate::checksum::Checksum;
use crate::config::Mode;

#[derive(Debug, Clone)]
pub struct MemoryStore {
    mode: Mode,
    max_size: u64,
    state: Arc<Mutex<State>>,
}

#[derive(Debug, Default)]
struct State {
    entries: HashMap<Checksum, Entry>,
    /// Use ticks to checksums, oldest first, for eviction.
    recency: BTreeMap<u64, Checksum>,
    used: u64,
    tick: u64,
}

#[derive(Debug)]
struct Entry {
    data: Bytes,
    tick: u64,
}

impl MemoryStore {
    pub fn new(mode: Mode, max_size: u64) -> Self {
        Self {
            mode,
            max_size,
            state: Arc::default(),
        }
    }

    pub fn read(&self, sum: &Checksum) -> Result<Bytes, LayerError> {
        let mut state = self.lock();
        let tick = state.next_tick();
        let Some(entry) = state.entries.get_mut(sum) else {
            return Err(LayerError::Miss);
        };

        let previous = std::mem::replace(&mut entry.tick, tick);
        let data = entry.data.clone();
        state.recency.remove(&previous);
        state.recency.insert(tick, sum.clone());
        Ok(data)
    }

    pub fn store(&self, sum: &Checksum, data: &Bytes) -> Stored {
        let size = data.len() as u64;
        let mut state = self.lock();
        if state.entries.contains_key(sum) {
            return Stored::AlreadyPresent;
        }
        if size > self.max_size {
            return Stored::TooLarge;
        }

        while state.used + size > self.max_size {
            if self.mode == Mode::Full || !state.evict_oldest() {
                return Stored::NoRoom;
            }
        }
        let tick = state.next_tick();
        state.used += size;
        state.recency.insert(tick, sum.clone());
        state.entries.insert(
            sum.clone(),
            Entry {
                data: data.clone(),
                tick,
            },
        );
        Stored::Written
    }

    pub fn used(&self) -> u64 {
        self.lock().used
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .expect("no thread panics holding the memory layer")
    }
}

impl State {
    fn next_tick(&mut self) -> u64 {
        self.tick += 1;
        self.tick
    }

    /// Drops the least recently used artifact; false when none is left.
    fn evict_oldest(&mut self) -> bool {
        let Some((_, sum)) = self.recency.pop_first() else {
            return false;
        };
        if let Some(entry) = self.entries.remove(&sum) {
            self.used -= entry.data.len() as u64;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn artifact(byte: u8, len: usize) -> (Checksum, Bytes) {
        let data = Bytes::from(vec![byte; len]);
        (Checksum::compute(&data), data)
    }

    #[test]
    fn a_read_refreshes_recency_so_the_other_artifact_is_evicted() {
        let store = MemoryStore::new(Mode::Lru, 50);
        let (a, a_data) = artifact(b'a', 20);
        let (b, b_data) = artifact(b'b', 20);
        let (c, c_data) = artifact(b'c', 20);

        store.store(&a, &a_data);
        store.store(&b, &b_data);
        store.read(&a).expect("a is held");
        let outcome = store.store(&c, &c_data);

        assert_eq!(outcome, Stored::Written);
        assert!(store.read(&a).is_ok());
        assert!(matches!(store.read(&b), Err(LayerError::Miss)));
        assert_eq!(store.used(), 40);
    }

    #[test]
    fn full_mode_keeps_what_it_has() {
        let store = MemoryStore::new(Mode::Full, 30);
        let (a, a_data) = artifact(b'a', 20);
        let (b, b_data) = artifact(b'b', 20);

        store.store(&a, &a_data);
        let outcome = store.store(&b, &b_data);

        assert_eq!(outcome, Stored::NoRoom);
        assert!(store.read(&a).is_ok());
    }

    #[test]
    fn an_artifact_over_max_size_is_never_held() {
        let store = MemoryStore::new(Mode::Lru, 10);
        let (a, a_data) = artifact(b'a', 20);

        assert_eq!(store.store(&a, &a_data), Stored::TooLarge);
        assert_eq!(store.used(), 0);
    }
}
