//! Slip UVs on the transform tools (spec transform-parity-2026-12-03 TX-01):
//! a moved point takes the UV that the **original** surface had at the
//! point's new position, so the texture stays still while the mesh moves
//! under it.
//!
//! - The UV comes from the polygon the point lands in, read with that
//!   polygon's own mapping (a left polygon with twice the UV density of the
//!   right one gives twice the UV change).
//! - Past the edge of the mesh the last polygon's mapping carries on.
//! - Only the part of the move along the surface counts: the landing spot
//!   is projected onto the original polygon, so a move along the normal
//!   leaves the UV as it was.
//! - Every UV map slips, and the polygons' own UVs too (provisional: the
//!   spec measured one map).
//!
//! A point on a UV seam has a different UV in each island. The landing
//! mapping is given to the point's corners in the island it lands in; its
//! corners in other islands carry on their own polygon's mapping.
//!
//! Edge Slide has its own rail-based slip (`edge_slide.rs`): its points
//! only ever move along an edge.
use crate::Mesh;
use crate::topology_cache::PointFaces;
use glam::{DVec2, DVec3};
use std::collections::HashMap;

/// How many rings of polygons round a moved point are searched for the
/// one it lands in. A move further than this carries on the mapping of the
/// nearest polygon found, as a move off the mesh does.
const SEARCH_RINGS: usize = 6;
/// A barycentric weight this far below zero still counts as inside (the
/// point sits on the polygon's edge).
const ON_EDGE: f64 = -1e-9;
/// Two UVs this close are the same corner of one island.
const SAME_UV: f64 = 1e-9;

/// Where a moved point landed on the original surface: a fan triangle of
/// one polygon (its corner indices) and the point's barycentric weights
/// there, which may be negative off the polygon (extrapolation).
#[derive(Clone, Copy, Debug)]
struct Landing {
    face: usize,
    corners: [usize; 3],
    weights: DVec3,
}
impl Landing {
    /// The landing's UV from a layer's corner UVs.
    fn uv(&self, corner_uv: impl Fn(usize, usize) -> Option<DVec2>) -> Option<DVec2> {
        let [a, b, c] = self.corners.map(|i| corner_uv(self.face, i));
        Some(a? * self.weights.x + b? * self.weights.y + c? * self.weights.z)
    }
}

/// Gives every point that moved between `base` and `out` the UVs the base
/// surface has at its new position (TX-01). `out` must have `base`'s
/// polygons; a tool that changed them is left alone.
pub fn slip_moved_points(base: &Mesh, out: &mut Mesh) {
    if base.vertices.len() != out.vertices.len() || base.faces.len() != out.faces.len() {
        return;
    }
    let face_uvs = base.faces.iter().any(|f| f.uv.is_some());
    if base.uv_maps.is_empty() && !face_uvs {
        return;
    }
    let point_faces = base.point_faces();
    let moved = crate::moved_points(&base.vertices, &out.vertices);
    for v in moved {
        let target = out.vertices[v as usize];
        let Some((landing, root)) = land(base, &point_faces, v, target) else {
            continue;
        };
        for name in base.uv_maps.keys() {
            let rows = &base.uv_maps[name];
            let get = |f: usize, i: usize| rows.get(f).and_then(|r| r.get(i).copied().flatten());
            let slipped = slip_point(base, &point_faces, v, target, landing, root, get);
            if let Some(out_rows) = out.uv_maps.get_mut(name) {
                for ((f, i), uv) in slipped {
                    out_rows[f][i] = Some(uv);
                }
            }
        }
        if face_uvs {
            let get =
                |f: usize, i: usize| base.faces[f].uv.as_ref().and_then(|uv| uv.get(i).copied());
            let slipped = slip_point(base, &point_faces, v, target, landing, root, get);
            for ((f, i), uv) in slipped {
                if let Some(row) = out.faces[f].uv.as_mut() {
                    row[i] = uv;
                }
            }
        }
    }
}

/// One layer's new UVs for point `v`'s corners, keyed by (polygon, corner).
fn slip_point(
    base: &Mesh,
    point_faces: &PointFaces,
    v: u32,
    target: DVec3,
    landing: Landing,
    root: usize,
    get: impl Fn(usize, usize) -> Option<DVec2> + Copy,
) -> Vec<((usize, usize), DVec2)> {
    let corner_of = |f: usize| base.faces[f].vertices.iter().position(|&x| x == v);
    let island_uv = corner_of(root).and_then(|i| get(root, i));
    let landed = landing.uv(get);
    let mut out = Vec::new();
    for &f in point_faces.of(v) {
        let f = f as usize;
        let Some(i) = corner_of(f) else {
            continue;
        };
        let Some(own) = get(f, i) else {
            continue;
        };
        let same_island = island_uv.is_some_and(|uv| uv.distance(own) < SAME_UV);
        let uv = if same_island {
            landed
        } else {
            // Another island: carry on this polygon's own mapping.
            best_in_face(base, f, target).and_then(|l| l.uv(get))
        };
        if let Some(uv) = uv {
            out.push(((f, i), uv));
        }
    }
    out
}

/// Finds where `target` lands, searching outward ring by ring from point
/// `v`'s polygons: the polygon that holds it, or the one it is least
/// outside of. Also returns the polygon round `v` the search came from, to
/// tell which UV island the landing belongs to.
fn land(base: &Mesh, point_faces: &PointFaces, v: u32, target: DVec3) -> Option<(Landing, usize)> {
    let mut root_of: HashMap<usize, usize> = HashMap::new();
    let mut ring: Vec<usize> = Vec::new();
    for &f in point_faces.of(v) {
        let f = f as usize;
        if root_of.insert(f, f).is_none() {
            ring.push(f);
        }
    }
    let mut best: Option<(Landing, usize, f64)> = None;
    for _ in 0..SEARCH_RINGS {
        for &f in &ring {
            if let Some(l) = best_in_face(base, f, target) {
                let score = l.weights.min_element();
                if best.as_ref().is_none_or(|b| score > b.2) {
                    best = Some((l, root_of[&f], score));
                }
            }
        }
        if best.as_ref().is_some_and(|b| b.2 >= ON_EDGE) || ring.is_empty() {
            break;
        }
        let mut next = Vec::new();
        for &f in &ring {
            let root = root_of[&f];
            for &p in &base.faces[f].vertices {
                for &g in point_faces.of(p) {
                    let g = g as usize;
                    if let std::collections::hash_map::Entry::Vacant(e) = root_of.entry(g) {
                        e.insert(root);
                        next.push(g);
                    }
                }
            }
        }
        ring = next;
    }
    best.map(|(l, root, _)| (l, root))
}

/// The fan triangle of polygon `f` that `target` (projected onto it) is
/// inside, or least outside of.
fn best_in_face(base: &Mesh, f: usize, target: DVec3) -> Option<Landing> {
    let vs = &base.faces[f].vertices;
    let at = |i: usize| base.vertices[vs[i] as usize];
    (1..vs.len().saturating_sub(1))
        .filter_map(|k| {
            let weights = barycentric(at(0), at(k), at(k + 1), target)?;
            Some(Landing {
                face: f,
                corners: [0, k, k + 1],
                weights,
            })
        })
        .max_by(|a, b| a.weights.min_element().total_cmp(&b.weights.min_element()))
}

/// `p`'s barycentric weights in triangle (a, b, c), after projecting it
/// onto the triangle's plane (so motion along the normal doesn't count).
/// None for a triangle with no area.
fn barycentric(a: DVec3, b: DVec3, c: DVec3, p: DVec3) -> Option<DVec3> {
    let (e0, e1, d) = (b - a, c - a, p - a);
    let (d00, d01, d11) = (e0.dot(e0), e0.dot(e1), e1.dot(e1));
    let (d20, d21) = (d.dot(e0), d.dot(e1));
    let denominator = d00 * d11 - d01 * d01;
    if denominator.abs() <= f64::EPSILON * d00 * d11 {
        return None;
    }
    let w1 = (d11 * d20 - d01 * d21) / denominator;
    let w2 = (d00 * d21 - d01 * d20) / denominator;
    Some(DVec3::new(1. - w1 - w2, w1, w2))
}
