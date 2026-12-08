//! Subdivide's Loop method (beyond Modo; Taz's subdivide kit offers it
//! through OpenSubdiv, here it is written from the paper instead: C. Loop,
//! "Smooth Subdivision Surfaces Based on Triangles", MSc thesis, University
//! of Utah, 1987). Each triangle becomes four; `polygon_subdivide.rs` builds
//! the polygons and carries UVs, maps and neighbours, this file places the
//! points.
//!
//! * An edge between two triangles gets 3/8 of each end and 1/8 of each
//!   opposite corner; an open edge, or one on the outline of the selected
//!   triangles, its middle (so an unselected neighbour still meets it).
//! * An inner point of valence n moves to (1 − nβ)·p + β·Σ neighbours,
//!   β = (5/8 − (3/8 + cos(2π/n)/4)²) / n.
//! * A point on exactly two border edges moves to 3/4·p + 1/8 of each
//!   border neighbour; a point on more stays (a corner).
//!
//! Only triangles take part: Loop's rules are for triangles, so a target
//! with any other polygon is refused (Triple them first). Edge weights and
//! smoothed UVs aren't used (UVs split straight).
use crate::Mesh;
use glam::DVec3;

/// The message for a target that isn't all triangles.
pub const LOOP_TRIANGLES_ONLY: &str =
    "Loop subdivides triangles only; triple the selected polygons first (Polygon > Triple)";

/// Loop's β for an inner point of valence `n`.
pub fn loop_beta(n: usize) -> f64 {
    let n = n.max(1) as f64;
    let c = 3. / 8. + (std::f64::consts::TAU / n).cos() / 4.;
    (5. / 8. - c * c) / n
}

/// Edge points: `edges` with, for each, the triangles of the patch on it
/// (`edge_faces`).
pub(crate) fn loop_edge_points(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    edge_faces: &[Vec<usize>],
) -> Vec<DVec3> {
    let p = |v: u32| mesh.vertices[v as usize];
    edges
        .iter()
        .zip(edge_faces)
        .map(|(&(a, b), faces)| {
            let mid = (p(a) + p(b)) / 2.;
            let [f, g] = faces.as_slice() else {
                return mid;
            };
            let opposite = |f: usize| {
                mesh.faces[f]
                    .vertices
                    .iter()
                    .copied()
                    .find(|&v| v != a && v != b)
            };
            match (opposite(*f), opposite(*g)) {
                (Some(c), Some(d)) => (p(a) + p(b)) * 3. / 8. + (p(c) + p(d)) / 8.,
                _ => mid,
            }
        })
        .collect()
}

/// Moves the patch's original points by Loop's rules into `vertices`.
/// `interior(e)`: edge `e` lies between two patch triangles.
pub(crate) fn loop_vertex_points(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    interior: &dyn Fn(usize) -> bool,
    vertices: &mut [DVec3],
) {
    #[derive(Clone, Default)]
    struct Around {
        ring: DVec3,
        count: usize,
        border: Vec<u32>,
    }
    let p = |v: u32| mesh.vertices[v as usize];
    let mut around: std::collections::BTreeMap<u32, Around> = Default::default();
    for (e, &(a, b)) in edges.iter().enumerate() {
        for (v, other) in [(a, b), (b, a)] {
            let entry = around.entry(v).or_default();
            entry.ring += p(other);
            entry.count += 1;
            if !interior(e) {
                entry.border.push(other);
            }
        }
    }
    for (v, a) in around {
        let old = p(v);
        vertices[v as usize] = match a.border.as_slice() {
            [] => {
                let beta = loop_beta(a.count);
                old * (1. - a.count as f64 * beta) + a.ring * beta
            }
            [x, y] => old * 0.75 + (p(*x) + p(*y)) / 8.,
            _ => old,
        };
    }
}
