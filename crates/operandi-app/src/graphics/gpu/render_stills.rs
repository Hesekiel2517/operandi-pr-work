//! Keep each view's resolved color while Cycles uses the same card.
use super::*;
use crate::graphics::budget_visibility::Class;

impl ViewportGpu {
    /// Placements sharing a draw list retire together. Give the group the
    /// priority of its most important placement, and charge its lists once.
    pub(in crate::graphics) fn render_donors(
        &self,
        priority: impl Fn(u64) -> (bool, Class),
    ) -> Vec<u64> {
        use std::cmp::Reverse;
        let mut groups = std::collections::BTreeMap::new();
        for (&id, b) in &self.resident {
            let key = (b.shared, if b.shared { b.generation } else { id });
            let rank = priority(id);
            let (importance, bytes, ids) = groups
                .entry(key)
                .or_insert_with(|| (rank, b.bytes, Vec::new()));
            *importance = (*importance).max(rank);
            *bytes += b
                .patches
                .as_ref()
                .map_or(0, |p| p.mesh_bytes(|_, owners| owners == 1));
            ids.push(id);
        }
        let mut groups: Vec<_> = groups.into_iter().collect();
        groups.sort_unstable_by_key(|(key, (rank, bytes, _))| (*rank, Reverse(*bytes), *key));
        groups
            .into_iter()
            .filter(|(_, (_, bytes, _))| *bytes > 0)
            .flat_map(|(_, (_, _, ids))| ids)
            .collect()
    }

    /// Count shared buffers only when retiring their last placement.
    pub(in crate::graphics) fn release_render_mesh(&mut self, id: u64) -> u64 {
        let bytes = self.mesh_bytes(id).unwrap_or(0);
        self.release_mesh_buffers(id);
        self.parked.remove(&id);
        bytes
    }

    pub(crate) fn still(&self, view: u32) -> Option<TextureId> {
        self.targets.get(&view).map(|target| target.id)
    }
}
