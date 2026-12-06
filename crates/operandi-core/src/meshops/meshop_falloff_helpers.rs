//! Falloff items under a mesh's Stack Helpers row (BEHAVIOR-MESHOP-SELECTIONS
//! MSS-51): a falloff item that only one mesh's ops use, directly or
//! through falloff groups (MSS-80), is listed there instead of at the top
//! of the Items list. One used by several meshes, by none, or with items
//! parented under it stays a top-level item (MSF-03).
use crate::Scene;
use crate::meshop_selection_items::MAX_GROUP_DEPTH;
use std::collections::{BTreeSet, HashMap};

impl Scene {
    /// The falloff items mesh `mesh`'s ops reach, once each, in first-use
    /// order: bottom op first, bottom row first, a group's rows right
    /// after the group.
    pub fn stack_falloffs(&self, mesh: u64) -> Vec<u64> {
        let mut out = Vec::new();
        let Some(stack) = self.item(mesh).and_then(|i| i.mesh_stack.as_ref()) else {
            return out;
        };
        for op in &stack.ops {
            for l in &op.falloffs {
                self.falloff_walk(l.falloff, 0, &mut out);
            }
        }
        out
    }

    /// Adds `id` and, for a group, its rows (depth-limited, so a damaged
    /// file's loop ends).
    fn falloff_walk(&self, id: u64, depth: usize, out: &mut Vec<u64>) {
        if depth > MAX_GROUP_DEPTH || out.contains(&id) {
            return;
        }
        if !self.item(id).is_some_and(crate::Item::is_falloff) {
            return;
        }
        out.push(id);
        for l in self.falloff_group(id).unwrap_or_default() {
            self.falloff_walk(l.falloff, depth + 1, out);
        }
    }

    /// Each falloff item listed under a Stack Helpers row, with its mesh:
    /// reached by exactly one mesh's ops and with no items parented
    /// under it.
    pub fn stack_owned_falloffs(&self) -> HashMap<u64, u64> {
        let mut users: HashMap<u64, BTreeSet<u64>> = HashMap::new();
        for mesh in self.items.iter().filter(|i| i.mesh_stack.is_some()) {
            for f in self.stack_falloffs(mesh.id) {
                users.entry(f).or_default().insert(mesh.id);
            }
        }
        if users.is_empty() {
            return HashMap::new();
        }
        let parents: BTreeSet<u64> = self.items.iter().filter_map(|i| i.parent).collect();
        users
            .into_iter()
            .filter(|(f, meshes)| meshes.len() == 1 && !parents.contains(f))
            .filter_map(|(f, meshes)| meshes.first().map(|m| (f, *m)))
            .collect()
    }

    /// The falloff items listed under mesh `mesh`'s Stack Helpers row, in
    /// first-use order.
    pub fn stack_helper_falloffs(&self, mesh: u64) -> Vec<u64> {
        let owned = self.stack_owned_falloffs();
        self.stack_falloffs(mesh)
            .into_iter()
            .filter(|f| owned.get(f) == Some(&mesh))
            .collect()
    }
}
