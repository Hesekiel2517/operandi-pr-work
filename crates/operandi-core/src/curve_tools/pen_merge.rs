//! Pen Merge (drag-tool parity v0.2, DT-15): with Merge on, a new point
//! that lands on a point the mesh already has reuses it, so the new polygon
//! shares that point instead of adding a copy. The viewport puts a click
//! within a few pixels of a mesh point exactly on it; Drop then welds.
use crate::edge_commands::weld_keeping;
use crate::{Mesh, Result};
use std::collections::BTreeMap;

/// How close (local units) a new point must be to an old one to reuse it.
/// The clicked point was put on the old one exactly and only went through
/// the item's world-to-local transform, so this only absorbs rounding.
pub const PEN_MERGE_TOLERANCE: f64 = 1e-6;

/// `mesh` with each point from `first_new` on that lies on an older point
/// welded onto it (the older point survives), and the old-to-new point
/// map; `None` when no new point lies on an old one.
pub(crate) fn merge_new_points(
    mesh: &Mesh,
    first_new: u32,
) -> Result<Option<(Mesh, Vec<Option<u32>>)>> {
    let old = &mesh.vertices[..first_new as usize];
    let mut onto: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for v in first_new..mesh.vertices.len() as u32 {
        let p = mesh.vertices[v as usize];
        if let Some(target) = old
            .iter()
            .position(|q| q.distance(p) <= PEN_MERGE_TOLERANCE)
        {
            onto.entry(target as u32).or_default().push(v);
        }
    }
    if onto.is_empty() {
        return Ok(None);
    }
    let groups: Vec<_> = onto
        .into_iter()
        .map(|(target, mut members)| {
            members.insert(0, target);
            (members, mesh.vertices[target as usize])
        })
        .collect();
    weld_keeping(
        mesh,
        &groups,
        |members| members.first().copied(),
        "Pen Merge",
    )
    .map(Some)
}
