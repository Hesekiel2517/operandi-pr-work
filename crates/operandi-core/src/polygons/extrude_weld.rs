//! Polygon Extrude reuses the points its new points land on (BF-Q1, Jason
//! 2026-12-03). A sideways extrude can move a new point exactly onto one of
//! the selection's own points (shift a quad by its own width). Instead of
//! two points in one place joined by a flat, zero-area side wall, the new
//! point merges into the existing one and the side walls that fold flat, or
//! that now cover another polygon exactly, are left out.
//!
//! This runs after `extrude_geometry` on its finished result, so the kernel
//! and its correspondence stay as they are; the weld is described by a
//! `ReductionCorrespondence` from the unwelded result, which carries stable
//! identities across it. When the weld would leave anything that isn't a
//! plain polygon (a wall that folds but still has area, or an invalid mesh)
//! the unwelded result is kept instead.
use crate::{EditCorrespondence, Mesh, ReductionCorrespondence};
use glam::DVec3;
use std::collections::BTreeSet;

/// Points closer than this, relative to the size of the coordinates
/// involved, count as landing on each other. Well below any modelling
/// precision, but above the rounding of a world-to-local round trip.
const LANDED_RELATIVE: f64 = 1e-9;

/// An extrude result after its landed points were merged.
pub(crate) struct WeldedExtrude {
    pub mesh: Mesh,
    /// From the unwelded result to `mesh`.
    pub plan: ReductionCorrespondence,
    /// Each unwelded polygon's index in `mesh` (None when left out).
    pub faces: Vec<Option<u32>>,
}

impl WeldedExtrude {
    /// `faces` (polygon indices of the unwelded result) in `mesh`, leaving
    /// out the ones that were dropped.
    pub fn remap(&self, faces: &[u32]) -> Vec<u32> {
        faces
            .iter()
            .filter_map(|&f| self.faces.get(f as usize).copied().flatten())
            .collect()
    }
}

/// Merge the new points of extrude `result` (with `correspondence`) that
/// land on one of the selection's original points. `None` when no point
/// landed, or when merging would not give a clean mesh.
pub(crate) fn weld_landed_points(
    result: &Mesh,
    correspondence: &EditCorrespondence,
) -> Option<WeldedExtrude> {
    let target = landed_targets(result, correspondence)?;
    let walls: BTreeSet<usize> = correspondence.walls.iter().map(|w| w.face).collect();
    let dropped = dropped_faces(result, &target, &walls)?;
    let mut out = result.clone();
    for f in out.faces.iter_mut() {
        for v in &mut f.vertices {
            *v = target[*v as usize];
        }
    }
    remap_creases(&mut out, &target);
    // Edge uses are rebuilt from the welded polygons below.
    out.attributes.extrude_edge_uses.clear();
    out.remove_faces(&dropped).ok()?;
    let points = crate::smooth_shift::compact(result, &mut out);
    out.attributes.extrude_edge_uses = out.edge_uses();
    out.validate().ok()?;
    let plan = weld_plan(result, &out, &points, &dropped, &target);
    plan.validate(result, &out).ok()?;
    let mut next = 0;
    let faces = (0..result.faces.len())
        .map(|f| {
            (!dropped.contains(&f)).then(|| {
                next += 1;
                next - 1
            })
        })
        .collect();
    Some(WeldedExtrude {
        mesh: out,
        plan,
        faces,
    })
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

/// The polygons the weld leaves out: those that fold flat onto a repeated
/// point, and side walls that cover another kept polygon exactly. `None`
/// when a polygon would repeat a point but still have area (not a plain
/// polygon, so the weld is not made).
fn dropped_faces(
    result: &Mesh,
    target: &[u32],
    walls: &BTreeSet<usize>,
) -> Option<BTreeSet<usize>> {
    let mut dropped = BTreeSet::new();
    let mut covered = BTreeSet::new();
    let welded: Vec<Vec<u32>> = result
        .faces
        .iter()
        .map(|f| f.vertices.iter().map(|&v| target[v as usize]).collect())
        .collect();
    // Caps and untouched polygons first, so a wall never wins over them.
    let order = (0..welded.len())
        .filter(|f| !walls.contains(f))
        .chain((0..welded.len()).filter(|f| walls.contains(f)));
    for f in order {
        let cycle = &welded[f];
        let points: BTreeSet<u32> = cycle.iter().copied().collect();
        if points.len() < cycle.len() {
            if !is_flat(result, cycle) {
                return None;
            }
            dropped.insert(f);
        } else if !covered.insert(points) {
            if !walls.contains(&f) {
                return None;
            }
            dropped.insert(f);
        }
    }
    Some(dropped)
}

/// Whether the closed path through `cycle` encloses no area (its Newell
/// normal vanishes), relative to the path's size.
fn is_flat(mesh: &Mesh, cycle: &[u32]) -> bool {
    let at = |i: usize| mesh.vertices[cycle[i % cycle.len()] as usize];
    let normal = (0..cycle.len()).fold(DVec3::ZERO, |n, i| n + at(i).cross(at(i + 1)));
    let size = (0..cycle.len()).fold(0_f64, |m, i| m.max(at(i).distance(at(i + 1))));
    normal.length() <= LANDED_RELATIVE * size.max(1.).powi(2)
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

/// The weld as a reduction of the unwelded result: kept points in order,
/// polygons whose points were all kept are the same polygons, and polygons
/// that now use a merged-into point are reconnected ones.
fn weld_plan(
    result: &Mesh,
    out: &Mesh,
    points: &[Option<u32>],
    dropped: &BTreeSet<usize>,
    target: &[u32],
) -> ReductionCorrespondence {
    let vertex_sources: Vec<u32> = (0..points.len() as u32)
        .filter(|&v| points[v as usize].is_some())
        .collect();
    let retired_vertices = (0..points.len() as u32)
        .filter(|&v| points[v as usize].is_none())
        .collect();
    let kept = (0..result.faces.len()).filter(|f| !dropped.contains(f));
    let face_sources: Vec<Option<u32>> = kept
        .map(|f| {
            let unchanged = result.faces[f]
                .vertices
                .iter()
                .all(|&v| target[v as usize] == v);
            unchanged.then_some(f as u32)
        })
        .collect();
    let same: BTreeSet<u32> = face_sources.iter().flatten().copied().collect();
    let retired_faces = (0..result.faces.len() as u32)
        .filter(|f| !same.contains(f))
        .collect();
    debug_assert_eq!(face_sources.len(), out.faces.len());
    ReductionCorrespondence {
        vertex_sources,
        face_sources,
        retired_vertices,
        retired_faces,
    }
}
