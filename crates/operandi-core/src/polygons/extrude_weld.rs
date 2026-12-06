//! Polygon Extrude reuses the points its new points land on (BF-Q1, Jason
//! 2026-12-03: "yes, merge", then "match modo"). A sideways extrude can move
//! a new point exactly onto one of the selection's own points (shift a quad
//! by its own width). The new point merges into the existing one, as the
//! reference does, and every polygon stays: a side wall that now passes
//! through a point twice loses the repeated corner (a flat triangle, kept as
//! a recorded degenerate polygon), and a wall that lands on another polygon
//! stays on it, the edge between them used by three polygons.
//!
//! This runs after `extrude_geometry` on its finished result, so the kernel
//! and its correspondence stay as they are; the weld is described by a
//! `ReductionCorrespondence` from the unwelded result, which carries stable
//! identities across it. When the weld would leave a polygon with fewer than
//! three points, or an invalid mesh, the unwelded result is kept instead.
use crate::{EditCorrespondence, Mesh, ReductionCorrespondence};
use std::collections::BTreeSet;

/// Points closer than this, relative to the size of the coordinates
/// involved, count as landing on each other. Well below any modelling
/// precision, but above the rounding of a world-to-local round trip.
const LANDED_RELATIVE: f64 = 1e-9;

/// An extrude result after its landed points were merged. Polygons keep
/// their indices.
pub(crate) struct WeldedExtrude {
    pub mesh: Mesh,
    /// From the unwelded result to `mesh`.
    pub plan: ReductionCorrespondence,
}

/// Merge the new points of extrude `result` (with `correspondence`) that
/// land on one of the selection's original points. `None` when no point
/// landed, or when merging would not give a valid mesh.
pub(crate) fn weld_landed_points(
    result: &Mesh,
    correspondence: &EditCorrespondence,
) -> Option<WeldedExtrude> {
    let target = landed_targets(result, correspondence)?;
    let mut out = result.clone();
    let welded: Vec<Vec<u32>> = result
        .faces
        .iter()
        .map(|f| f.vertices.iter().map(|&v| target[v as usize]).collect())
        .collect();
    let changed: Vec<bool> = welded
        .iter()
        .zip(result.faces.iter())
        .map(|(w, f)| *w != f.vertices)
        .collect();
    for (f, cycle) in welded.into_iter().enumerate() {
        if changed[f] {
            out.faces[f].vertices = cycle;
            drop_repeated_corners(&mut out, f)?;
        }
    }
    remap_creases(&mut out, &target);
    let points = crate::smooth_shift::compact(result, &mut out);
    // Edges used by three polygons are recorded, as Thick facing records
    // them; flat walls are recorded as degenerate polygons.
    out.attributes.extrude_edge_uses = out.edge_uses();
    for f in (0..out.faces.len()).filter(|&f| changed[f]) {
        if out.normal(f) == glam::DVec3::ZERO {
            out.attributes.degenerate_faces.insert(f as u32);
        }
    }
    out.validate().ok()?;
    let plan = weld_plan(&points, &changed);
    plan.validate(result, &out).ok()?;
    Some(WeldedExtrude { mesh: out, plan })
}

/// The point each point of `result` becomes: itself, or for a new point
/// that landed on one of the selection's original points, that point.
/// `None` when nothing landed.
fn landed_targets(result: &Mesh, correspondence: &EditCorrespondence) -> Option<Vec<u32>> {
    let originals = correspondence.source_vertex_count;
    let new_points = originals..result.vertices.len();
    if new_points.is_empty() {
        return None;
    }
    // Candidates: the original points the new points were made from (the
    // selection's points), sorted along X so each lookup is a short scan.
    let mut candidates: Vec<u32> = correspondence.vertex_sources[new_points.clone()].to_vec();
    candidates.sort_unstable();
    candidates.dedup();
    let at = |v: u32| result.vertices[v as usize];
    let scale = candidates
        .iter()
        .copied()
        .chain(new_points.clone().map(|v| v as u32))
        .fold(1_f64, |m, v| m.max(at(v).abs().max_element()));
    let tolerance = LANDED_RELATIVE * scale;
    candidates.sort_by(|&a, &b| at(a).x.total_cmp(&at(b).x));
    let mut target: Vec<u32> = (0..result.vertices.len() as u32).collect();
    let mut landed = false;
    for v in new_points {
        let p = result.vertices[v];
        let start = candidates.partition_point(|&c| at(c).x < p.x - tolerance);
        let hit = candidates[start..]
            .iter()
            .take_while(|&&c| at(c).x <= p.x + tolerance)
            // A point that didn't move (a zero extent, or a falloff weight
            // of zero) sits on its own source point: that is no landing.
            .find(|&&c| c != correspondence.vertex_sources[v] && at(c).distance(p) <= tolerance);
        if let Some(&c) = hit {
            target[v] = c;
            landed = true;
        }
    }
    landed.then_some(target)
}

/// Drop the corners of polygon `f` that repeat an earlier point of its
/// cycle, with every per-corner record. `None` when fewer than three
/// points would be left.
fn drop_repeated_corners(mesh: &mut Mesh, f: usize) -> Option<()> {
    let mut seen = BTreeSet::new();
    let repeats: Vec<usize> = mesh.faces[f]
        .vertices
        .iter()
        .enumerate()
        .filter(|(_, v)| !seen.insert(**v))
        .map(|(c, _)| c)
        .collect();
    if mesh.faces[f].vertices.len() - repeats.len() < 3 {
        return None;
    }
    fn remove<T>(row: Option<&mut Vec<T>>, c: usize) {
        if let Some(row) = row
            && c < row.len()
        {
            row.remove(c);
        }
    }
    // Last first, so earlier corner numbers stay put.
    for &c in repeats.iter().rev() {
        let face = &mut mesh.faces[f];
        face.vertices.remove(c);
        remove(face.uv.as_mut(), c);
        for map in mesh.uv_maps.values_mut() {
            remove(map.get_mut(f), c);
        }
        let a = &mut mesh.attributes;
        for m in a.typed_maps.values_mut() {
            remove(m.corners.get_mut(f), c);
        }
        for m in a.corner_weights.values_mut() {
            remove(m.get_mut(f), c);
        }
        for m in a.corner_colors.values_mut() {
            remove(m.get_mut(f), c);
        }
        for m in a.corner_normals.values_mut() {
            if let Some(row) = m.get_mut(f)
                && c < row.len()
            {
                row.remove(c);
            }
        }
        for m in a.uv_records.values_mut() {
            remove(m.get_mut(f), c);
        }
    }
    Some(())
}

/// Creases on a merged point move to the point it merged into; one that
/// would join a point to itself, or repeat another crease, goes.
fn remap_creases(out: &mut Mesh, target: &[u32]) {
    let mut seen = BTreeSet::new();
    out.attributes.creases.retain_mut(|c| {
        let (a, b) = (target[c.a as usize], target[c.b as usize]);
        (c.a, c.b) = (a.min(b), a.max(b));
        a != b && seen.insert((c.a, c.b))
    });
}

/// The weld as a reduction of the unwelded result: kept points in order;
/// polygons that use no merged point are the same polygons, and polygons
/// that now use a merged-into point are reconnected ones.
fn weld_plan(points: &[Option<u32>], changed: &[bool]) -> ReductionCorrespondence {
    let vertex_sources = (0..points.len() as u32)
        .filter(|&v| points[v as usize].is_some())
        .collect();
    let retired_vertices = (0..points.len() as u32)
        .filter(|&v| points[v as usize].is_none())
        .collect();
    let face_sources = (0..changed.len() as u32)
        .map(|f| (!changed[f as usize]).then_some(f))
        .collect();
    let retired_faces = (0..changed.len() as u32)
        .filter(|&f| changed[f as usize])
        .collect();
    ReductionCorrespondence {
        vertex_sources,
        face_sources,
        retired_vertices,
        retired_faces,
    }
}
