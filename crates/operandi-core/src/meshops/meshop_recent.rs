//! What a deformer worked out from inputs that don't change while its
//! effector or cage is dragged: the last few results, by a hash of what
//! they were worked out from.
use glam::DVec3;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

/// How many are kept: a step or two being edited, plus the copies other
/// evaluations make.
const KEEP: usize = 4;

pub(crate) struct Recent<T>(Mutex<Vec<(u64, Arc<T>)>>);

impl<T> Recent<T> {
    pub const fn new() -> Self {
        Self(Mutex::new(Vec::new()))
    }

    /// The result for `key`, made with `make` when it isn't kept.
    pub fn get(&self, key: u64, make: impl FnOnce() -> T) -> Arc<T> {
        let lock = || self.0.lock().unwrap_or_else(|e| e.into_inner());
        let mut kept = lock();
        if let Some(at) = kept.iter().position(|(k, _)| *k == key) {
            let hit = kept.remove(at);
            let found = hit.1.clone();
            kept.insert(0, hit);
            return found;
        }
        // Not while it is worked out: that can take a while.
        drop(kept);
        let made = Arc::new(make());
        let mut kept = lock();
        kept.insert(0, (key, made.clone()));
        kept.truncate(KEEP);
        made
    }
}

/// A key from lists of points (their lengths count) and anything else.
pub(crate) fn key(points: &[&[DVec3]], other: impl Hash) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for list in points {
        list.len().hash(&mut h);
        for p in *list {
            p.to_array().map(f64::to_bits).hash(&mut h);
        }
    }
    other.hash(&mut h);
    h.finish()
}
