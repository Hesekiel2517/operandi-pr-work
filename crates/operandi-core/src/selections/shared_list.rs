//! A list that copies in constant time: the copies share one allocation
//! until one of them is changed.
//!
//! The selected points, edges, polygons and items of a scene
//! (`Selection`, `ComponentSelection`, `StackSelection`) hold one entry
//! per selected element. The scene is copied before every command and
//! compared after it, and each undo step keeps a copy from before and one
//! from after. As plain lists, 13 million selected polygons were 52 MB
//! copied and compared for every command, and twice more in every undo
//! step, whether or not the command touched the selection (huge-scene
//! work, 2026-12-06). Shared, a copy is a pointer and an unchanged list
//! compares by address.
//!
//! The sorted-set twin is `shared_set.rs`; this one keeps order, because
//! a selection remembers the order its elements were picked in.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::sync::{Arc, Weak};

/// A `Vec` behind a shared pointer. Reads go straight to the list; the
/// first change to a shared copy gives it a list of its own.
///
/// Ask for `&mut` access only to change the list: borrowing it mutably
/// copies it when another handle shares it, even if nothing is then
/// changed.
#[derive(Clone)]
pub struct SharedList<T>(Arc<Vec<T>>);

impl<T> SharedList<T> {
    pub fn new() -> Self {
        Self::default()
    }
    /// For serde's `skip_serializing_if`, which needs a plain function.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// True when both are the same allocation, which implies equal
    /// content. False does not imply different content.
    pub fn same(a: &Self, b: &Self) -> bool {
        Arc::ptr_eq(&a.0, &b.0)
    }
}
impl<T> SharedList<T> {
    /// Remembers this list as it is now (see [`Witness`]).
    pub fn witness(&self) -> Witness<T> {
        Witness(Arc::downgrade(&self.0))
    }
    /// Whether this is the list `witness` was taken from, unchanged since.
    pub fn is(&self, witness: &Witness<T>) -> bool {
        std::ptr::eq(Arc::as_ptr(&self.0), witness.0.as_ptr())
    }
}
/// One list as it was at one moment, remembered by its allocation and
/// without keeping its entries alive: a way to say "this exact list was
/// already checked" (`multi_active::check_selected`).
///
/// Sound because every change to a `SharedList` goes through
/// `Arc::make_mut`, which moves the list to a new allocation whenever
/// another handle or a witness still refers to the old one, and because a
/// witness keeps the old allocation's address from being used again. So a
/// list that still matches its witness has the entries it had then. Never
/// change a `SharedList` any other way (`Arc::get_mut`, interior
/// mutability).
pub struct Witness<T>(Weak<Vec<T>>);

impl<T: Clone> SharedList<T> {
    /// The list itself when nothing else shares it, else a copy.
    pub fn into_vec(self) -> Vec<T> {
        Arc::unwrap_or_clone(self.0)
    }
    /// Takes the list out, leaving this one empty (`std::mem::take` for
    /// callers that want a plain `Vec`).
    pub fn take(&mut self) -> Vec<T> {
        std::mem::take(self).into_vec()
    }
}
impl<T> Default for SharedList<T> {
    fn default() -> Self {
        Self(Arc::new(Vec::new()))
    }
}
impl<T: std::fmt::Debug> std::fmt::Debug for SharedList<T> {
    /// Prints as the list does, so test failures and logs read as before.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
impl<T> std::ops::Deref for SharedList<T> {
    type Target = Vec<T>;
    fn deref(&self) -> &Vec<T> {
        &self.0
    }
}
impl<T: Clone> std::ops::DerefMut for SharedList<T> {
    /// Copies the list first when another handle still shares it.
    fn deref_mut(&mut self) -> &mut Vec<T> {
        Arc::make_mut(&mut self.0)
    }
}
impl<T> AsRef<[T]> for SharedList<T> {
    fn as_ref(&self) -> &[T] {
        &self.0
    }
}
impl<T> std::borrow::Borrow<[T]> for SharedList<T> {
    fn borrow(&self) -> &[T] {
        &self.0
    }
}
impl<T: PartialEq> PartialEq for SharedList<T> {
    fn eq(&self, other: &Self) -> bool {
        Self::same(self, other) || self.0 == other.0
    }
}
impl<T: Eq> Eq for SharedList<T> {}
impl<T: PartialEq> PartialEq<Vec<T>> for SharedList<T> {
    fn eq(&self, other: &Vec<T>) -> bool {
        *self.0 == *other
    }
}
impl<T: PartialEq> PartialEq<SharedList<T>> for Vec<T> {
    fn eq(&self, other: &SharedList<T>) -> bool {
        *self == *other.0
    }
}
impl<T: PartialEq> PartialEq<[T]> for SharedList<T> {
    fn eq(&self, other: &[T]) -> bool {
        self.0.as_slice() == other
    }
}
impl<T: PartialEq> PartialEq<&[T]> for SharedList<T> {
    fn eq(&self, other: &&[T]) -> bool {
        self.0.as_slice() == *other
    }
}
impl<T: PartialEq, const N: usize> PartialEq<[T; N]> for SharedList<T> {
    fn eq(&self, other: &[T; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}
impl<T: PartialEq, const N: usize> PartialEq<&[T; N]> for SharedList<T> {
    fn eq(&self, other: &&[T; N]) -> bool {
        self.0.as_slice() == other.as_slice()
    }
}
impl<T: std::hash::Hash> std::hash::Hash for SharedList<T> {
    /// Hashes as the list does.
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.0.hash(state)
    }
}
impl<T> From<Vec<T>> for SharedList<T> {
    fn from(list: Vec<T>) -> Self {
        Self(Arc::new(list))
    }
}
impl<T: Clone> From<&[T]> for SharedList<T> {
    fn from(list: &[T]) -> Self {
        Self(Arc::new(list.to_vec()))
    }
}
impl<T, const N: usize> From<[T; N]> for SharedList<T> {
    fn from(list: [T; N]) -> Self {
        Self(Arc::new(Vec::from(list)))
    }
}
impl<T: Clone> From<SharedList<T>> for Vec<T> {
    fn from(list: SharedList<T>) -> Self {
        list.into_vec()
    }
}
impl<T> FromIterator<T> for SharedList<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Self(Arc::new(iter.into_iter().collect()))
    }
}
impl<T: Clone> Extend<T> for SharedList<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        let mut iter = iter.into_iter().peekable();
        // Nothing to add: a shared list stays shared.
        if iter.peek().is_some() {
            Arc::make_mut(&mut self.0).extend(iter);
        }
    }
}
impl<'a, T: Copy + 'a> Extend<&'a T> for SharedList<T> {
    fn extend<I: IntoIterator<Item = &'a T>>(&mut self, iter: I) {
        Extend::<T>::extend(self, iter.into_iter().copied());
    }
}
impl<T: Clone> IntoIterator for SharedList<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;
    fn into_iter(self) -> Self::IntoIter {
        self.into_vec().into_iter()
    }
}
impl<'a, T> IntoIterator for &'a SharedList<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}
impl<'a, T: Clone> IntoIterator for &'a mut SharedList<T> {
    type Item = &'a mut T;
    type IntoIter = std::slice::IterMut<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        Arc::make_mut(&mut self.0).iter_mut()
    }
}
impl<T: Serialize> Serialize for SharedList<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}
impl<'de, T: Deserialize<'de>> Deserialize<'de> for SharedList<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Vec::deserialize(deserializer).map(Self::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_share_until_one_changes() {
        let a: SharedList<u32> = (0..4).collect();
        let mut b = a.clone();
        assert!(SharedList::same(&a, &b));
        // Reading and adding nothing keep them shared.
        assert!(b.contains(&3));
        assert_eq!(b[1], 1);
        b.extend(std::iter::empty::<u32>());
        assert!(SharedList::same(&a, &b));
        b.push(9);
        assert!(!SharedList::same(&a, &b));
        assert_eq!(a, [0, 1, 2, 3]);
        assert_eq!(b, vec![0, 1, 2, 3, 9]);
        assert_ne!(a, b);
        // Equal content in two allocations is still equal.
        b.pop();
        assert!(!SharedList::same(&a, &b));
        assert_eq!(a, b);
    }

    #[test]
    fn saves_and_prints_as_a_plain_list() {
        let list: SharedList<(u32, u32)> = vec![(0, 1), (2, 3)].into();
        let plain = vec![(0u32, 1u32), (2, 3)];
        assert_eq!(
            serde_json::to_string(&list).unwrap(),
            serde_json::to_string(&plain).unwrap()
        );
        assert_eq!(format!("{list:?}"), format!("{plain:?}"));
        let back: SharedList<(u32, u32)> = serde_json::from_str("[[0,1],[2,3]]").unwrap();
        assert_eq!(back, list);
    }

    #[test]
    fn taking_leaves_it_empty_and_the_other_copy_whole() {
        let mut a: SharedList<u32> = vec![5, 6].into();
        let b = a.clone();
        assert_eq!(a.take(), vec![5, 6]);
        assert!(a.is_empty());
        assert_eq!(b, [5, 6]);
    }

    #[test]
    fn a_witness_knows_its_list_until_the_list_changes() {
        let mut a: SharedList<u32> = vec![1, 2, 3].into();
        let seen = a.witness();
        let copy = a.clone();
        assert!(a.is(&seen) && copy.is(&seen));
        // Equal entries elsewhere are another list.
        assert!(!SharedList::from(vec![1u32, 2, 3]).is(&seen));
        drop(copy);
        // The only handle left, changed in place: no longer the list seen,
        // even when changed back.
        a.push(4);
        assert!(!a.is(&seen));
        a.pop();
        assert!(!a.is(&seen));
        // Gone altogether: nothing new takes its place.
        let seen = a.witness();
        drop(a);
        for _ in 0..64 {
            assert!(!SharedList::from(vec![1u32, 2, 3]).is(&seen));
        }
    }

    /// What every command and undo step rely on: a copy of a scene with
    /// components and items selected copies none of the lists, and the
    /// two compare without reading them.
    #[test]
    fn a_copied_scene_shares_its_selection_lists() {
        use crate::Scene;
        let mut scene = Scene::default();
        scene.selection.vertices = vec![0, 1, 2].into();
        scene.selection.edges = vec![(0, 1)].into();
        scene.selection.faces = vec![0].into();
        scene.selection.also = vec![7, 8].into();
        scene
            .selection
            .others
            .entry(7)
            .or_default()
            .faces
            .extend([3u32, 4]);
        let copy = scene.clone();
        let (a, b) = (&scene.selection, &copy.selection);
        assert!(SharedList::same(&a.vertices, &b.vertices));
        assert!(SharedList::same(&a.edges, &b.edges));
        assert!(SharedList::same(&a.faces, &b.faces));
        assert!(SharedList::same(&a.also, &b.also));
        assert!(SharedList::same(&a.others[&7].faces, &b.others[&7].faces));
        assert_eq!(a, b);
    }
}
