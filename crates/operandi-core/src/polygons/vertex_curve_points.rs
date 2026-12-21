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
/// segments ([`check_bevel_points`] refuses the cases that weren't
/// measured, and a distance longer than the segment). Returns the mesh, with every
/// replaced point removed, the new points and the old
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
        if mesh.is_polyline(f) && !closed(mesh, f) {
            for &(v, d) in &wanted {
                while let Some(at) = cut_at(&out, v) {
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

/// Whether curve `f` is closed.
fn closed(mesh: &Mesh, f: usize) -> bool {
    matches!(
        mesh.attributes.representations.get(f),
        Some(crate::PolygonRepresentation::Polyline { closed: true, .. })
    )
}

/// The corner of open curve `out` at point `v` that Vertex Bevel cuts, if
/// any: an inner one. Cuts come in pairs, so the first and last corners
/// stay the ends.
fn cut_at(out: &OutFace, v: u32) -> Option<usize> {
    let n = out.vertices.len();
    (1..n.saturating_sub(1)).find(|&at| out.vertices[at] == v)
}

/// Refuses the Vertex Bevel cases on curve points that weren't measured
/// (#1868; see CMB-Q2 in docs/SPECIFICATION_QUESTIONS.md): a point of a
/// closed curve, and an inner curve point that polygons also use.
pub(crate) fn check_bevel_points(mesh: &Mesh, selected: &[u32]) -> Result<()> {
    for &v in selected {
        for &f in mesh.point_faces().of(v) {
            let f = f as usize;
            if !mesh.is_polyline(f) {
                continue;
            }
            if closed(mesh, f) {
                return Err(
                    "Vertex Bevel can't cut points of a closed curve yet; nothing changed".into(),
                );
            }
            let vs = &mesh.faces[f].vertices;
            let inner = vs[1..vs.len() - 1].contains(&v);
            if inner && on_surface(mesh, v) {
                return Err("Vertex Bevel can't cut a curve point that polygons also use yet; nothing changed".into());
            }
        }
    }
    Ok(())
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
        // Not measured (CMB-Q2): refused rather than guessed.
        if distance > length {
            return Err(
                "Vertex Bevel Inset is longer than a curve segment; nothing changed".into(),
            );
        }
        let id = u32::try_from(vertices.len()).map_err(|_| "Mesh point budget exceeded")?;
        vertices.push(p + along / length * distance);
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
