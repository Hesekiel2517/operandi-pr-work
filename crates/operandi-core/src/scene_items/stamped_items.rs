//! A scene's item list with a content stamp (huge-scene B4, the first
//! change counter; workstream D builds on it).
//!
//! Caches that depend on the items (the picking surface first) used to
//! find out whether anything changed by comparing every item with a copy
//! they kept, and copying them all again after a change: with 100,000
//! items that was milliseconds on every pointer move. The stamp answers
//! "maybe changed?" at once, the way `MeshSlot`'s stamp does for a mesh:
//!
//! - Equal stamps mean equal items. A copy keeps its stamp; any mutable
//!   access (`DerefMut`, `iter_mut`, `push`, indexing to change a field)
//!   takes a fresh one, whether or not it then changes anything.
//! - Different stamps say nothing: compare the items as before. A cache
//!   that finds them equal can remember the new stamp.
//!
//! Copies also share the list itself (workstream D2): a copy is a
//! pointer, and the first mutable access to a shared copy gives it a list
//! of its own, at the moment it takes its fresh stamp. Every command
//! copies the scene several times and every undo step keeps two copies;
//! with 100,000 items each copy was 100 ms and 180 MB, whether or not the
//! command touched an item. So ask for `&mut` access only to change
//! something: a loop that borrows every item mutably "just in case"
//! copies the whole list.
//!
//! `Item` holds no interior mutability (no cells or locks; a mesh slot's
//! lazily opened copy has the same contents), so nothing changes the items
//! without going through `&mut`.
use crate::Item;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// Stamps count up from 1, shared by every list, so two lists never get
/// the same stamp by chance.
static NEXT_STAMP: AtomicU64 = AtomicU64::new(1);

fn next_stamp() -> u64 {
    NEXT_STAMP.fetch_add(1, Ordering::Relaxed)
}

/// The scene's items (`Scene::items`). Reads and edits go through the
/// `Vec<Item>` it derefs to; saved files see the plain list.
pub struct StampedItems {
    items: Arc<Vec<Item>>,
    stamp: u64,
}

impl Serialize for StampedItems {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.items.serialize(serializer)
    }
}
impl<'de> Deserialize<'de> for StampedItems {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::deserialize(deserializer).map(Self::from)
    }
}

impl StampedItems {
    /// The content stamp: equal stamps mean equal items (module comment).
    pub fn stamp(&self) -> u64 {
        self.stamp
    }

    /// `Vec::insert`. Its own method, not through `DerefMut`, so a call
    /// whose arguments read the list (`items.insert(items.len(), item)`)
    /// still compiles, as it did on a plain `Vec`.
    pub fn insert(&mut self, index: usize, item: Item) {
        (**self).insert(index, item);
    }

    /// `Vec::remove`, its own method for the same reason as `insert`.
    pub fn remove(&mut self, index: usize) -> Item {
        (**self).remove(index)
    }

    /// True when both are the same allocation: a copy neither side has
    /// borrowed mutably since.
    pub fn same(a: &Self, b: &Self) -> bool {
        Arc::ptr_eq(&a.items, &b.items)
    }

    /// The list's allocation: an identity for as long as some handle
    /// keeps that allocation alive.
    pub fn addr(&self) -> usize {
        Arc::as_ptr(&self.items) as usize
    }

    /// Swaps in `items`, which the caller knows to equal the current ones
    /// (the same items without their lazily opened mesh copies,
    /// `static_mesh::shed_open_copies`), so the stamp is kept.
    pub(crate) fn replace_with_equal(&mut self, items: Vec<Item>) {
        debug_assert_eq!(self.items.len(), items.len());
        self.items = Arc::new(items);
    }

    /// The plain list, giving up the stamp: the list itself when nothing
    /// else shares it, else a copy.
    pub fn into_vec(self) -> Vec<Item> {
        Arc::unwrap_or_clone(self.items)
    }
}

impl Default for StampedItems {
    fn default() -> Self {
        Vec::new().into()
    }
}

impl Clone for StampedItems {
    fn clone(&self) -> Self {
        Self {
            items: self.items.clone(),
            stamp: self.stamp,
        }
    }
}

impl std::fmt::Debug for StampedItems {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.items.fmt(f)
    }
}

/// Equal stamps answer at once; otherwise the items are compared.
impl PartialEq for StampedItems {
    fn eq(&self, other: &Self) -> bool {
        self.stamp == other.stamp || Self::same(self, other) || self.items == other.items
    }
}

impl From<Vec<Item>> for StampedItems {
    fn from(items: Vec<Item>) -> Self {
        Self {
            items: Arc::new(items),
            stamp: next_stamp(),
        }
    }
}

impl From<StampedItems> for Vec<Item> {
    fn from(list: StampedItems) -> Self {
        list.into_vec()
    }
}

impl FromIterator<Item> for StampedItems {
    fn from_iter<I: IntoIterator<Item = Item>>(iter: I) -> Self {
        Vec::from_iter(iter).into()
    }
}

impl std::ops::Deref for StampedItems {
    type Target = Vec<Item>;
    fn deref(&self) -> &Vec<Item> {
        &self.items
    }
}

/// Room left for new items when a shared list is copied to be changed:
/// a sixteenth of its length, and never fewer than four.
const HEADROOM_SHARE: usize = 16;
const HEADROOM_LEAST: usize = 4;

fn headroom(len: usize) -> usize {
    (len / HEADROOM_SHARE).max(HEADROOM_LEAST)
}

/// Any mutable access may change the items: a fresh stamp, and a list
/// of its own when a copy still shares this one.
impl std::ops::DerefMut for StampedItems {
    fn deref_mut(&mut self) -> &mut Vec<Item> {
        self.stamp = next_stamp();
        if Arc::get_mut(&mut self.items).is_none() {
            // A plain copy is exactly full, so the usual next step, adding
            // an item, would move the whole list a second time and leave
            // it at twice the size; that slack would then sit in every
            // undo step sharing the list.
            let mut own = Vec::with_capacity(self.items.len() + headroom(self.items.len()));
            own.extend(self.items.iter().cloned());
            self.items = Arc::new(own);
        }
        Arc::get_mut(&mut self.items).expect("made unshared above")
    }
}

impl IntoIterator for StampedItems {
    type Item = Item;
    type IntoIter = std::vec::IntoIter<Item>;
    fn into_iter(self) -> Self::IntoIter {
        self.into_vec().into_iter()
    }
}

impl<'a> IntoIterator for &'a StampedItems {
    type Item = &'a Item;
    type IntoIter = std::slice::Iter<'a, Item>;
    fn into_iter(self) -> Self::IntoIter {
        self.items.iter()
    }
}

impl<'a> IntoIterator for &'a mut StampedItems {
    type Item = &'a mut Item;
    type IntoIter = std::slice::IterMut<'a, Item>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter_mut()
    }
}

impl Extend<Item> for StampedItems {
    fn extend<I: IntoIterator<Item = Item>>(&mut self, iter: I) {
        (**self).extend(iter);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Scene;

    #[test]
    fn copies_keep_the_stamp_and_edits_change_it() {
        let mut scene = Scene::default();
        scene.new_mesh().unwrap();
        let copy = scene.clone();
        assert_eq!(copy.items.stamp(), scene.items.stamp());
        // A read keeps it.
        let _ = scene.items.iter().count();
        assert_eq!(copy.items.stamp(), scene.items.stamp());
        // An edit, even one that ends up changing nothing, takes a new one.
        scene.items[0].name = "Box".into();
        assert_ne!(copy.items.stamp(), scene.items.stamp());
        let before = scene.items.stamp();
        for item in &mut scene.items {
            item.visible = true;
        }
        assert_ne!(scene.items.stamp(), before);
    }

    #[test]
    fn copies_share_the_list_until_one_is_edited() {
        let mut scene = Scene::default();
        scene.new_mesh().unwrap();
        let copy = scene.clone();
        assert!(StampedItems::same(&scene.items, &copy.items));
        let _ = scene.items.iter().count();
        assert!(StampedItems::same(&scene.items, &copy.items));
        scene.items[0].name = "Box".into();
        assert!(!StampedItems::same(&scene.items, &copy.items));
        assert_eq!(copy.items[0].name, "Mesh");
        // The plain list of a shared copy is a copy; the other is whole.
        let again = copy.clone();
        assert_eq!(again.items.into_vec().len(), 1);
        assert_eq!(copy.items.len(), 1);
    }

    #[test]
    fn equality_is_by_contents_when_stamps_differ() {
        let mut a = Scene::default();
        a.new_mesh().unwrap();
        let mut b = a.clone();
        b.items[0].visible = true; // already true: new stamp, same items
        assert_ne!(a.items.stamp(), b.items.stamp());
        assert_eq!(a.items, b.items);
        b.items[0].name = "Other".into();
        assert_ne!(a.items, b.items);
    }

    #[test]
    fn saved_as_a_plain_list() {
        let mut scene = Scene::default();
        scene.new_mesh().unwrap();
        let list = serde_json::to_value(&scene.items).unwrap();
        assert_eq!(list, serde_json::to_value(&*scene.items).unwrap());
        let back: StampedItems = serde_json::from_value(list).unwrap();
        assert_eq!(back, scene.items);
    }
}
