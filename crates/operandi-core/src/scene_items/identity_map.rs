//! The identities of every item's mesh, by item id (`IdentityScene::meshes`),
//! shared between copies and stamped like the item list (stamped_items.rs;
//! huge-scene D5b).
//!
//! The editor copies this table several times per command (the staged
//! editor, the undo step's before and after) and checks it against the
//! scene two or three times. With 100,000 items each copy rebuilt a
//! 100,000-entry tree and each check walked it: most of what a click cost.
//!
//! - A copy is a pointer; the first mutable access to a shared copy gives
//!   it a table of its own.
//! - Any mutable access takes a fresh stamp and forgets what the table
//!   passed. Equal stamps mean equal tables.
//! - The table remembers the item list (by its stamp) and the allocation
//!   marks it last passed its checks against, so the same check on the
//!   same table and items is answered at once.
use crate::LazyIdentity;
use serde::{Serialize, Serializer};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

/// Stamps count up from 1, shared by every table.
static NEXT_STAMP: AtomicU64 = AtomicU64::new(1);

fn next_stamp() -> u64 {
    NEXT_STAMP.fetch_add(1, Ordering::Relaxed)
}

/// What a table last passed.
#[derive(Clone, Copy, Default)]
struct Passed {
    /// The stamp of the item list it passed `IdentityScene::validate`
    /// against; 0 for none (stamps start at 1).
    items: u64,
    /// The epoch, next identity and generation its scopes passed
    /// `IdentityRuntime::validate_current` against; epoch 0 for none.
    marks: (u64, u64, u64),
}

pub struct IdentityMap {
    map: Arc<BTreeMap<u64, LazyIdentity>>,
    stamp: u64,
    passed: Mutex<Passed>,
}

impl IdentityMap {
    fn passed(&self) -> Passed {
        *self.passed.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn remember(&self, change: impl FnOnce(&mut Passed)) {
        change(&mut self.passed.lock().unwrap_or_else(|e| e.into_inner()));
    }

    /// Whether this table passed `IdentityScene::validate` against the
    /// item list with this stamp.
    pub(crate) fn passed_items(&self, items_stamp: u64) -> bool {
        items_stamp != 0 && self.passed().items == items_stamp
    }

    /// Remembers that it did.
    pub(crate) fn note_passed_items(&self, items_stamp: u64) {
        self.remember(|p| p.items = items_stamp);
    }

    /// Whether every scope here passed against `epoch`, with the
    /// allocator at `next` and `generation`. Both only grow, and a scope
    /// that passed stays good as they do: it needs an identity range
    /// below `next` and a generation of at most `generation`.
    pub(crate) fn passed_marks(&self, epoch: u64, next: u64, generation: u64) -> bool {
        let (e, n, g) = self.passed().marks;
        e != 0 && e == epoch && n <= next && g <= generation
    }

    /// Remembers that they did.
    pub(crate) fn note_passed_marks(&self, epoch: u64, next: u64, generation: u64) {
        self.remember(|p| p.marks = (epoch, next, generation));
    }
}

impl Default for IdentityMap {
    fn default() -> Self {
        BTreeMap::new().into()
    }
}

impl From<BTreeMap<u64, LazyIdentity>> for IdentityMap {
    fn from(map: BTreeMap<u64, LazyIdentity>) -> Self {
        Self {
            map: Arc::new(map),
            stamp: next_stamp(),
            passed: Mutex::default(),
        }
    }
}

impl Clone for IdentityMap {
    fn clone(&self) -> Self {
        Self {
            map: self.map.clone(),
            stamp: self.stamp,
            passed: Mutex::new(self.passed()),
        }
    }
}

impl std::fmt::Debug for IdentityMap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.map.fmt(f)
    }
}

impl Serialize for IdentityMap {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.map.serialize(serializer)
    }
}

/// Equal stamps answer at once; otherwise the tables are compared.
impl PartialEq for IdentityMap {
    fn eq(&self, other: &Self) -> bool {
        self.stamp == other.stamp || Arc::ptr_eq(&self.map, &other.map) || self.map == other.map
    }
}
impl Eq for IdentityMap {}

impl std::ops::Deref for IdentityMap {
    type Target = BTreeMap<u64, LazyIdentity>;
    fn deref(&self) -> &Self::Target {
        &self.map
    }
}

impl std::ops::DerefMut for IdentityMap {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.stamp = next_stamp();
        *self.passed.get_mut().unwrap_or_else(|e| e.into_inner()) = Passed::default();
        Arc::make_mut(&mut self.map)
    }
}

impl<'a> IntoIterator for &'a IdentityMap {
    type Item = (&'a u64, &'a LazyIdentity);
    type IntoIter = std::collections::btree_map::Iter<'a, u64, LazyIdentity>;
    fn into_iter(self) -> Self::IntoIter {
        self.map.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_share_and_remember_until_one_is_changed() {
        let mut table = IdentityMap::default();
        table.note_passed_items(7);
        table.note_passed_marks(3, 100, 5);
        let copy = table.clone();
        assert!(copy == table);
        assert!(copy.passed_items(7) && !copy.passed_items(8));
        // The allocator moved on: still good. Another epoch, or marks
        // from before the pass: not known.
        assert!(copy.passed_marks(3, 100, 5) && copy.passed_marks(3, 150, 6));
        assert!(!copy.passed_marks(4, 150, 6));
        assert!(!copy.passed_marks(3, 99, 5) && !copy.passed_marks(3, 100, 4));
        // A mutable borrow, even one that changes nothing, forgets.
        let _ = table.len();
        assert!(table.passed_items(7));
        table.retain(|_, _| true);
        assert!(!table.passed_items(7) && !table.passed_marks(3, 100, 5));
        assert!(copy.passed_items(7));
        assert!(copy == table);
        // Nothing passed yet never matches, whatever is asked.
        assert!(!IdentityMap::default().passed_items(0));
        assert!(!IdentityMap::default().passed_marks(0, 0, 0));
    }
}
