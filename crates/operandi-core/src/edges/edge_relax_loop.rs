//! Edge Relax on a closed loop of edges (ER-Q02: Operandi's own rule, a
//! deviation from the reference approved by Jason on 2026-12-02; the
//! reference treats a loop as a chain with an arbitrary start and throws
//! points across it).
//!
//! A loop has no ends, so every point is recomputed, once, from the four
//! points around it (two on each side), leaving itself out:
//! - the curve runs from its left neighbour to its right neighbour;
//! - at each neighbour it follows the circle through that neighbour, the
//!   point beyond it and the neighbour on the far side, so a point that
//!   was pushed off a round loop is put back exactly on its circle;
//! - the curve is a cubic Hermite sized to match a circular arc between
//!   those two directions, and the point keeps its place along the chord
//!   between its neighbours (as on open chains).
//!
//! Points go most-out-of-line first, each using the points already moved,
//! so one bad point is fixed before its neighbours are worked out from it.
//! A clean round loop stays as it is; corners of a square loop round off.
//! Offset has no effect on a loop (it slides a chain's ends, and a loop
//! has none). Tension × Depth scales the arc-sized tangents, as on chains
//! (provisional: the reference's loop rule isn't copied, ER-Q02).
use super::edge_relax_chain::hermite;
use crate::{Mesh, Result};
use glam::DVec3;

/// Below this squared area (mesh units⁴) three points count as in line.
const IN_LINE: f64 = 1e-18;
/// Below this angle (radians) the two directions count as parallel.
const PARALLEL: f64 = 1e-9;

/// Direction of travel at `m` on the circle through `l`, `m`, `r` (in that
/// order round the loop); the straight `l`→`r` when they are in line.
fn circle_tangent(l: DVec3, m: DVec3, r: DVec3) -> DVec3 {
    let chord = (r - l).normalize_or_zero();
    let (a, b) = (l - m, r - m);
    let normal = a.cross(b);
    let den = 2. * normal.length_squared();
    if den < IN_LINE {
        return chord;
    }
    let centre =
        m + (normal.cross(a) * b.length_squared() + b.cross(normal) * a.length_squared()) / den;
    let tangent = normal.cross(m - centre).normalize_or_zero();
    if tangent.dot(chord) < 0. {
        -tangent
    } else {
        tangent
    }
}

/// Where point `i` of the loop `p` belongs, worked out from the two points
/// on each side of it.
fn relaxed_point(p: &[DVec3], i: usize, strength: f64) -> DVec3 {
    let n = p.len();
    let at = |k: isize| p[(i as isize + k).rem_euclid(n as isize) as usize];
    let (l2, l1, me, r1, r2) = (at(-2), at(-1), at(0), at(1), at(2));
    let d0 = circle_tangent(l2, l1, r1);
    let d1 = circle_tangent(l1, r1, r2);
    let axis = r1 - l1;
    let span = axis.length_squared();
    if span < IN_LINE {
        return me;
    }
    // Hermite tangents that trace a circular arc turning by `turn`
    // (4 r tan(turn / 4), with the chord 2 r sin(turn / 2)).
    let turn = d0.dot(d1).clamp(-1., 1.).acos();
    let scale = if turn > PARALLEL {
        2. * (turn / 4.).tan() / (turn / 2.).sin()
    } else {
        1.
    };
    let size = span.sqrt() * scale * strength;
    let t = (me - l1).dot(axis) / span;
    hermite(l1, d0 * size, r1, d1 * size, t)
}

/// Relax the closed loop `ring` (four or more points, in order) of `mesh`
/// into `out`.
pub(super) fn relax_loop(mesh: &Mesh, out: &mut Mesh, ring: &[u32], strength: f64) -> Result<()> {
    let mut p: Vec<DVec3> = ring.iter().map(|&v| mesh.vertices[v as usize]).collect();
    let mut order: Vec<(f64, usize)> = (0..p.len())
        .map(|i| (p[i].distance(relaxed_point(&p, i, strength)), i))
        .collect();
    // Most out of line first; ties go round the loop in order.
    order.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.1.cmp(&y.1)));
    for (_, i) in order {
        p[i] = relaxed_point(&p, i, strength);
        if !p[i].is_finite() {
            return Err("Edge Relax couldn't work out a point of the loop".into());
        }
    }
    for (&v, q) in ring.iter().zip(p) {
        out.vertices[v as usize] = q;
    }
    Ok(())
}
