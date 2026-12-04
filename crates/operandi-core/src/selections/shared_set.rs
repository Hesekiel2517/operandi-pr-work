//! A sorted set that copies in constant time: the copies share one
//! allocation until one of them is changed.
//!
//! The locked and hidden sets of an item (`element_state.rs`) hold one
//! entry per point and polygon when a whole mesh is hidden. The scene is
//! copied for every undo step, and the viewport keeps each item's sets
//! beside its drawn geometry and compares them every frame. With plain
//! sets, Hide Selected on a 47-million-triangle scene copied and compared
//! some 70 million entries per frame, which froze the app (a tester's
//! machine, 2026-12-04). Shared, a copy is a pointer and an unchanged set
//! compares by address.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeSet;
use std::sync::Arc;

/// A `BTreeSet` behind a shared pointer. Reads go straight to the set;
/// the first change to a shared copy gives it a set of its own.
#[derive(Clone, Debug)]
pub struct SharedSet<T>(Arc<BTreeSet<T>>);

impl<T> SharedSet<T> {
    /// For serde's `skip_serializing_if`, which needs a plain function.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// True when both are the same allocation, which implies equal
    /// content.
    pub fn same(a: &Self, b: &Self) -> bool {
        Arc::ptr_eq(&a.0, &b.0)
    }
}
impl<T> Default for SharedSet<T> {
    fn default() -> Self {
        Self(Arc::new(BTreeSet::new()))
    }
}
impl<T> std::ops::Deref for SharedSet<T> {
    type Target = BTreeSet<T>;
    fn deref(&self) -> &BTreeSet<T> {
        &self.0
    }
}
impl<T: Clone> std::ops::DerefMut for SharedSet<T> {
    /// Copies the set first when another handle still shares it.
    fn deref_mut(&mut self) -> &mut BTreeSet<T> {
        Arc::make_mut(&mut self.0)
    }
}
impl<T: PartialEq> PartialEq for SharedSet<T> {
    fn eq(&self, other: &Self) -> bool {
        Self::same(self, other) || self.0 == other.0
    }
}
impl<T: Eq> Eq for SharedSet<T> {}
impl<T> From<BTreeSet<T>> for SharedSet<T> {
    fn from(set: BTreeSet<T>) -> Self {
        Self(Arc::new(set))
    }
}
impl<T: Ord> FromIterator<T> for SharedSet<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Self(Arc::new(iter.into_iter().collect()))
    }
}
impl<T: Ord + Clone> Extend<T> for SharedSet<T> {
    fn extend<I: IntoIterator<Item = T>>(&mut self, iter: I) {
        let mut iter = iter.into_iter().peekable();
        // Nothing to add: a shared set stays shared.
        if iter.peek().is_some() {
            Arc::make_mut(&mut self.0).extend(iter);
        }
    }
}
impl<'a, T: Ord + Copy + 'a> Extend<&'a T> for SharedSet<T> {
    fn extend<I: IntoIterator<Item = &'a T>>(&mut self, iter: I) {
        Extend::<T>::extend(self, iter.into_iter().copied());
    }
}
impl<T: Clone> IntoIterator for SharedSet<T> {
    type Item = T;
    type IntoIter = std::collections::btree_set::IntoIter<T>;
    /// The set itself when nothing else shares it, else a copy.
    fn into_iter(self) -> Self::IntoIter {
        Arc::unwrap_or_clone(self.0).into_iter()
    }
}
impl<'a, T> IntoIterator for &'a SharedSet<T> {
    type Item = &'a T;
    type IntoIter = std::collections::btree_set::Iter<'a, T>;
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}
impl<T: Serialize> Serialize for SharedSet<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}
impl<'de, T: Deserialize<'de> + Ord> Deserialize<'de> for SharedSet<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        BTreeSet::deserialize(deserializer).map(Self::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_share_until_one_changes() {
        let a: SharedSet<u32> = (0..4).collect();
        let mut b = a.clone();
        assert!(SharedSet::same(&a, &b));
        // Reading and adding nothing keep them shared.
        assert!(b.contains(&3));
        b.extend(std::iter::empty::<u32>());
        assert!(SharedSet::same(&a, &b));
        b.insert(9);
        assert!(!SharedSet::same(&a, &b));
        assert_eq!(a.len(), 4);
        assert_eq!(b.len(), 5);
        assert_ne!(a, b);
        // Equal content in two allocations is still equal.
        b.remove(&9);
        assert!(!SharedSet::same(&a, &b));
        assert_eq!(a, b);
    }

    /// What the viewport and undo rely on: a copy of a scene with a mesh
    /// hidden whole copies no hidden entries.
    #[test]
    fn a_copied_scene_shares_its_hidden_sets() {
        use crate::{ElementKind, ElementOp, Mesh, Mode, Scene};
        let mut scene = Scene::default();
        scene.new_mesh().unwrap();
        let id = scene.items[0].id;
        scene.items[0].mesh = Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 1)
            .unwrap()
            .into();
        scene.selection.mode = Mode::Item;
        scene.selection.item = Some(id);
        scene
            .edit_elements(ElementKind::Hide, ElementOp::Selected)
            .unwrap();
        let hidden = &scene.items[0].elements.hidden;
        assert_eq!((hidden.vertices.len(), hidden.faces.len()), (8, 6));
        let copy = scene.clone();
        let copied = &copy.items[0].elements.hidden;
        assert!(SharedSet::same(&copied.vertices, &hidden.vertices));
        assert!(SharedSet::same(&copied.faces, &hidden.faces));
        assert_eq!(copy.items[0].elements, scene.items[0].elements);
    }

    #[test]
    fn saves_as_a_plain_list() {
        let a: SharedSet<u32> = [3, 1, 2].into_iter().collect();
        let text = serde_json::to_string(&a).unwrap();
        assert_eq!(text, "[1,2,3]");
        assert_eq!(serde_json::from_str::<SharedSet<u32>>(&text).unwrap(), a);
    }
}
