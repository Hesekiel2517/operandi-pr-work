//! Which points a new vertex map's Init Value goes on: weight, colour and
//! absolute morph maps alike (NMS-01..16). The other points get no value,
//! which isn't the same as 0.
use crate::weight_map_edit::selected_points;
use crate::{Item, Mode, Protection, Scene};
use std::collections::BTreeMap;

/// The points of each of `meshes` (the active ones) a new map starts on.
///
/// - The current mode's selection: points, or the points of the selected
///   edges or polygons. A selection on any of the meshes limits them all,
///   so a mesh without one gets no values (NMS-10).
/// - Nothing selected: every point a free polygon uses, and loose points
///   (NMS-05, NMS-11).
/// - Items mode: every point (NMS-06). Materials mode and the other tag
///   modes aren't measured (NMS-Q5): every point there too.
pub(crate) fn new_map_points(scene: &Scene, meshes: &[u64]) -> BTreeMap<u64, Vec<u32>> {
    let components = matches!(
        scene.selection.mode,
        Mode::Vertex | Mode::Edge | Mode::Polygon
    ) && scene.tag_mode().is_none();
    let items = || meshes.iter().filter_map(|&id| scene.item(id));
    if components {
        let selected: BTreeMap<u64, Vec<u32>> = items()
            .map(|item| {
                let n = item.mesh.vertices.len() as u32;
                let points = selected_points(scene, item.id).into_iter();
                (item.id, points.filter(|&v| v < n).collect())
            })
            .collect();
        if selected.values().any(|points| !points.is_empty()) {
            return selected;
        }
    }
    items()
        .map(|item| {
            let every = 0..item.mesh.vertices.len() as u32;
            let points = match blocked_points(item).filter(|_| components) {
                Some(blocked) => every.filter(|&v| !blocked[v as usize]).collect(),
                None => every.collect(),
            };
            (item.id, points)
        })
        .collect()
}

/// Flags the points that only hidden or locked polygons use (NMS-11);
/// `None` when the mesh has no hidden or locked geometry.
fn blocked_points(item: &Item) -> Option<Vec<bool>> {
    let protection = Protection::of(&item.mesh, &item.elements)?;
    let n = item.mesh.vertices.len();
    let (mut blocked, mut free) = (vec![false; n], vec![false; n]);
    for (f, face) in (0u32..).zip(item.mesh.faces.iter()) {
        let flags = if protection.face_blocked(f) {
            &mut blocked
        } else {
            &mut free
        };
        for &v in &face.vertices {
            flags[v as usize] = true;
        }
    }
    for (b, f) in blocked.iter_mut().zip(free) {
        *b &= !f;
    }
    Some(blocked)
}
