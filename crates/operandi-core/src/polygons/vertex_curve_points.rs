//! What the vertex tools do with curve points (#1868, spec
//! `curve-in-mesh-1868` CM-08..CM-10).
//!
//! - Vertex Bevel replaces an inner curve point by two points, each at the
//!   Inset distance from it along one of its two curve segments (CM-08).
//!   A curve's end point is left alone.
//! - A point shared by polygons and a curve: the polygons' corner is cut as
//!   usual and the curve keeps the original point (CM-09, CM-10).
//! - Vertex Extrude ignores points only curves use (CM-02).
use crate::edge_commands::{OutFace, finish, rebuild};
use crate::{Mesh, Result};
use glam::DVec3;
use std::collections::BTreeSet;

/// Whether point `v` is used by a polygon that isn't a curve.
pub(crate) fn on_surface(mesh: &Mesh, v: u32) -> bool {
    mesh.point_faces()
        .of(v)
        .iter()
        .any(|&f| !mesh.is_polyline(f as usize))
}

/// Whether point `v` is used by a curve.
pub(crate) fn on_curve(mesh: &Mesh, v: u32) -> bool {
    mesh.point_faces()
        .of(v)
        .iter()
        .any(|&f| mesh.is_polyline(f as usize))
}

/// The surface polygons that may use `v`, in rising order: the corner cut's
/// fan never takes in a curve (CM-09, CM-10).
pub(crate) fn surface_faces_at(mesh: &Mesh, v: u32) -> Vec<u32> {
    mesh.point_faces()
        .of(v)
        .iter()
        .copied()
        .filter(|&f| !mesh.is_polyline(f as usize))
        .collect()
}

/// CM-08 on `mesh`: each point of `points` (`(point, distance)`) that is an
/// inner point of a curve, and that no polygon of `surface` uses, is
/// replaced in that curve by two points, `distance` along each of its two
/// segments. A distance longer than the segment stops at its far end, as
/// Vertex Bevel's polygon cuts do (VX-B05). Returns the mesh, with every
/// replaced point removed, the new points (selected afterwards) and the old
/// number of every point kept.
pub(crate) fn bevel_curve_points(
    mesh: &Mesh,
    points: &[(u32, f64)],
    curve_only: &dyn Fn(u32) -> bool,
) -> Result<(Mesh, Vec<u32>, Vec<usize>)> {
    let wanted: Vec<(u32, f64)> = points
        .iter()
        .copied()
        .filter(|&(v, d)| d > 0. && curve_only(v))
        .collect();
    if wanted.is_empty() {
        return Ok((mesh.clone(), Vec::new(), (0..mesh.vertices.len()).collect()));
    }
    let mut vertices = mesh.vertices.clone();
    let mut copies = Vec::new();
    let mut made = Vec::new();
    let mut replaced = BTreeSet::new();
    let mut faces = Vec::with_capacity(mesh.faces.len());
    for f in 0..mesh.faces.len() {
        let mut out = OutFace::copy(mesh, f, mesh.faces[f].vertices.clone());
        if mesh.is_polyline(f) {
            for &(v, d) in &wanted {
                while let Some(at) = cut_at(mesh, &out, f, v) {
                    split_corner(&mut out, at, d, &mut vertices, &mut copies, &mut made)?;
                    replaced.insert(v);
                }
            }
        }
        faces.push(out);
    }
    let out = finish(
        rebuild(mesh, vertices, faces, &copies, "Vertex Bevel")?,
        "Vertex Bevel",
    )?;
    let cleaned = crate::mesh_cleanup::remove_unreferenced(&out, Some(&replaced))?;
    let made = made
        .into_iter()
        .filter_map(|id| cleaned.survivors.binary_search(&(id as usize)).ok())
        .map(|i| i as u32)
        .collect();
    Ok((
        finish(cleaned.mesh, "Vertex Bevel")?,
        made,
        cleaned.survivors,
    ))
}

/// The corner of curve `out` (source curve `f`) at point `v` that Vertex
/// Bevel cuts, if any: one with a curve segment on each side (any corner of
/// a closed curve, an inner one of an open curve). Cuts come in pairs, so
/// the first and last corners stay the ends.
fn cut_at(mesh: &Mesh, out: &OutFace, f: usize, v: u32) -> Option<usize> {
    let closed = matches!(
        mesh.attributes.representations.get(f),
        Some(crate::PolygonRepresentation::Polyline { closed: true, .. })
    );
    let n = out.vertices.len();
    (0..n).find(|&at| out.vertices[at] == v && n >= 3 && (closed || (at > 0 && at + 1 < n)))
}

/// Replaces corner `at` of curve `out` by a cut toward its previous and its
/// next corner.
fn split_corner(
    out: &mut OutFace,
    at: usize,
    distance: f64,
    vertices: &mut Vec<DVec3>,
    copies: &mut Vec<(u32, u32)>,
    made: &mut Vec<u32>,
) -> Result<()> {
    let n = out.vertices.len();
    let v = out.vertices[at];
    let p = vertices[v as usize];
    let mut cuts = [0u32; 2];
    for (slot, other) in [(at + n - 1) % n, (at + 1) % n].into_iter().enumerate() {
        let along = vertices[out.vertices[other] as usize] - p;
        let length = along.length();
        if length <= 1e-12 {
            return Err("Vertex Bevel needs curve segments longer than zero".into());
        }
        let id = u32::try_from(vertices.len()).map_err(|_| "Mesh point budget exceeded")?;
        vertices.push(p + along / length * distance.min(length));
        copies.push((id, v));
        made.push(id);
        cuts[slot] = id;
    }
    // The cut corners take the old corner's data (a curve's corners carry
    // no surface UVs to blend).
    let source = out.donors[at].map(|corner| vec![(corner, 1.)]);
    if out.blends.is_empty() {
        out.blends = vec![None; n];
    }
    out.vertices.splice(at..=at, cuts);
    out.donors.splice(at..=at, [None, None]);
    out.blends.splice(at..=at, [source.clone(), source]);
    Ok(())
}
