//! Poly Haul under a falloff (FET-56..61, measured by hand 2026-12-30): each
//! corner goes its own share of Extrude, Offset and Bevel.
//!
//! A corner of weight 0 gets no new point: the polygon stays joined to the old
//! one and the sides there become triangles (FET-57). Ours, where the
//! reference leaves a fault: Bevel does the same instead of stacking two points
//! (FET-58), and with every corner at 0 nothing changes, where the reference
//! deletes the polygon (FET-59).
use super::poly_haul_modes::HaulOutcome;
use crate::polygons::falloff_topology::is_zero_weight;
use crate::{ExtrudeMode, ExtrudeUvs, Mesh, Result};
use glam::DVec3;
use std::collections::BTreeSet;

/// Strip corners this near a still end (metres) are on it.
const SAME_PLACE: f64 = 1e-9;

/// Whether the falloff leaves point `v` where it is.
pub(super) fn is_still(weights: Option<&[f64]>, v: u32) -> bool {
    weights.is_some_and(|w| is_zero_weight(w, v))
}

fn all_still(source: &Mesh, faces: &[u32], weights: Option<&[f64]>) -> bool {
    let mut corners = faces
        .iter()
        .flat_map(|&f| &source.faces[f as usize].vertices);
    corners.all(|&v| is_still(weights, v))
}

/// `mesh`, made from a source by adding points, with each added point put back
/// into the point it came from where that one is still. `pairs`: (source
/// point, added point). Source points keep their numbers.
fn rejoined(
    mesh: Mesh,
    pairs: impl Iterator<Item = (u32, u32)>,
    weights: Option<&[f64]>,
) -> Result<Mesh> {
    let groups: Vec<_> = pairs
        .filter(|&(old, new)| old != new && is_still(weights, old))
        .map(|(old, new)| (vec![old, new], mesh.vertices[old as usize]))
        .collect();
    if groups.is_empty() {
        return Ok(mesh);
    }
    Ok(crate::edge_commands::weld(&mesh, &groups, "Poly Haul")?.0)
}

/// `faces` moved by `offset` with walls round them, and the moved polygons.
pub(super) fn extruded(
    source: &Mesh,
    faces: &[u32],
    offset: DVec3,
    weights: Option<&[f64]>,
) -> Result<HaulOutcome> {
    if all_still(source, faces, weights) {
        return Ok(super::poly_haul_modes::keep(source.clone()));
    }
    let r = crate::extrude_geometry(
        source,
        faces,
        offset,
        1,
        ExtrudeMode::Auto,
        ExtrudeUvs::default(),
        None,
        weights,
    )?;
    let first_new = source.vertices.len();
    let sources = r.correspondence.vertex_sources;
    let pairs = (first_new..sources.len()).map(|new| (sources[new], new as u32));
    Ok(HaulOutcome {
        mesh: rejoined(r.mesh, pairs, weights)?,
        faces: Some(r.caps),
        points: None,
    })
}

/// Bevel on polygon `f`: an inset.
pub(super) fn inset(source: &Mesh, f: u32, inset: f64, weights: Option<&[f64]>) -> Result<Mesh> {
    if all_still(source, &[f], weights) {
        return Ok(source.clone());
    }
    let mesh = crate::inset::inset_each_corner(source, f, inset, weights)?;
    let old = source.faces[f as usize].vertices.iter().copied();
    let new = mesh.faces[f as usize].vertices.clone();
    rejoined(mesh, old.zip(new), weights)
}

/// Bevel on an edge: each end by its own weight (FET-60).
pub(super) fn bevel_edge(
    source: &Mesh,
    a: u32,
    b: u32,
    inset: f64,
    weights: Option<&[f64]>,
) -> Result<Mesh> {
    if is_still(weights, a) && is_still(weights, b) {
        return Ok(source.clone());
    }
    let edge = [(a, b)];
    let (mesh, strip) = crate::edge_bevel::edge_bevel_geometry_weighted(
        source, &edge, inset, 1, 100., true, weights,
    )?;
    let Some(still) = [a, b].into_iter().find(|&v| is_still(weights, v)) else {
        return Ok(mesh);
    };
    // The strip's corners there are in one place: one point.
    let place = source.vertices[still as usize];
    let corners: BTreeSet<u32> = strip.iter().flat_map(|&(x, y)| [x, y]).collect();
    let there: Vec<u32> = (corners.into_iter())
        .filter(|&v| mesh.vertices[v as usize].distance(place) < SAME_PLACE)
        .collect();
    if there.len() < 2 {
        return Ok(mesh);
    }
    Ok(crate::edge_commands::weld(&mesh, &[(there, place)], "Poly Haul")?.0)
}
