//! Bones inside a Follow Animation (`follow_extension.rs`): closed
//! meshes that move with a figure's rig (a bone, a skull, a jaw) hold the
//! flesh that lies inside them or close round them. Every such point of
//! the cloth, its own and the ones a solid adds inside, is bound at the
//! start to the bone triangle nearest it, by where on the triangle and
//! how far off it in the triangle's frame, and then moves exactly with
//! that triangle as the bone moves and bends. The flesh further out is
//! carried by the solid's elasticity and the Follow spring, so it lags
//! and jiggles round a bone that holds it from inside.
//!
//! Operandi's own code.

use rapier3d::math::{Matrix, Vector};
use serde::{Deserialize, Serialize};

use crate::error::{PhysicsError, Result};
use crate::setup::Vec3;

/// Shorter than this a triangle has no direction.
const TINY: f32 = 1.0e-12;

/// One bone: a closed mesh, its place once per whole frame from the
/// Follow's first frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FollowBone {
    pub triangles: Vec<[u32; 3]>,
    /// Per whole frame, every point of the bone, world space.
    pub frames: Vec<Vec<Vec3>>,
    /// Flesh this close outside the bone is held too, metres.
    #[serde(default)]
    pub margin: f32,
}

impl FollowBone {
    pub(crate) fn validate(&self, id: u64, frames: usize) -> Result<()> {
        let bad = |m: &str| {
            Err(PhysicsError::InvalidSetup(format!(
                "cloth {id}: follow bone: {m}"
            )))
        };
        let n = self.frames.first().map_or(0, Vec::len);
        if self.triangles.is_empty() || n == 0 {
            return bad("a bone needs triangles and points");
        }
        if self.frames.len() != frames || self.frames.iter().any(|f| f.len() != n) {
            return bad("a bone has a place per point for every frame of the follow");
        }
        if self.triangles.iter().flatten().any(|&v| v as usize >= n) {
            return bad("a triangle names a point the bone hasn't");
        }
        if !self
            .frames
            .iter()
            .flatten()
            .flatten()
            .all(|v| v.is_finite())
        {
            return bad("a bone point isn't finite");
        }
        if !(self.margin.is_finite() && self.margin >= 0.0) {
            return bad("the margin is 0 or more");
        }
        Ok(())
    }

    /// Point `j` of frame index `k`.
    fn at(&self, k: usize, j: u32) -> Vector {
        self.frames[k][j as usize].into()
    }
}

/// A cloth point held by a bone triangle.
#[derive(Clone, Debug)]
pub(crate) struct Held {
    pub point: u32,
    bone: u32,
    corners: [u32; 3],
    weights: [f32; 3],
    /// Its offset from the triangle in the triangle's frame.
    offset: Vector,
}

/// Every point of `points` (at the start) inside one of `bones` or within
/// its margin, bound to the nearest triangle of that bone.
pub(crate) fn bind(points: &[Vector], bones: &[FollowBone]) -> Vec<Held> {
    let mut out = Vec::new();
    for (i, &p) in points.iter().enumerate() {
        let near = (bones.iter().enumerate())
            .filter_map(|(b, bone)| {
                let (t, w, d) = nearest_triangle(p, bone)?;
                let inside = contains(p, bone);
                (inside || d <= bone.margin).then_some((b, t, w, d))
            })
            .min_by(|x, y| x.3.total_cmp(&y.3));
        let Some((b, t, weights, _)) = near else {
            continue;
        };
        let bone = &bones[b];
        let corners = bone.triangles[t];
        let [a, bb, c] = corners.map(|j| bone.at(0, j));
        let on = a * weights[0] + bb * weights[1] + c * weights[2];
        out.push(Held {
            point: i as u32,
            bone: b as u32,
            corners,
            weights,
            offset: frame(a, bb, c).transpose() * (p - on),
        });
    }
    out
}

/// Where held point `h` is with its bone at frame index `k`.
fn place(h: &Held, bones: &[FollowBone], k: usize) -> Vector {
    let bone = &bones[h.bone as usize];
    let [a, b, c] = h.corners.map(|j| bone.at(k, j));
    let on = a * h.weights[0] + b * h.weights[1] + c * h.weights[2];
    on + frame(a, b, c) * h.offset
}

/// Where held point `h` is `t` through the step from frame index `k0`
/// to `k1`.
pub(crate) fn place_at(h: &Held, bones: &[FollowBone], (k0, k1): (usize, usize), t: f32) -> Vector {
    let (a, b) = (place(h, bones, k0), place(h, bones, k1));
    a + (b - a) * t
}

/// A triangle's frame: along its first edge, across, and its normal.
pub(crate) fn frame(a: Vector, b: Vector, c: Vector) -> Matrix {
    let along = (b - a).normalize_or(Vector::X);
    let normal = (b - a).cross(c - a).normalize_or(Vector::Y);
    let across = normal.cross(along);
    Matrix::from_cols(along, across, normal)
}

/// The triangle of `bone` (at its first frame) nearest `p`: its index,
/// the barycentric weights of the nearest point and the distance.
fn nearest_triangle(p: Vector, bone: &FollowBone) -> Option<(usize, [f32; 3], f32)> {
    (bone.triangles.iter().enumerate())
        .map(|(t, tri)| {
            let [a, b, c] = tri.map(|j| bone.at(0, j));
            let w = nearest_weights(p, a, b, c);
            let q = a * w[0] + b * w[1] + c * w[2];
            (t, w, (q - p).length())
        })
        .min_by(|x, y| x.2.total_cmp(&y.2))
}

/// Whether `p` is inside `bone` at its first frame: a ray along +X,
/// nudged off round numbers, crosses its surface an odd number of times.
fn contains(p: Vector, bone: &FollowBone) -> bool {
    let q = p + Vector::new(0.0, 1.3e-5, 0.7e-5);
    let crossings = (bone.triangles.iter())
        .filter(|tri| {
            let [a, b, c] = tri.map(|j| bone.at(0, j) - q);
            let edge = |u: Vector, v: Vector| u.y * v.z - u.z * v.y;
            let (wa, wb, wc) = (edge(b, c), edge(c, a), edge(a, b));
            let same = (wa > 0.0 && wb > 0.0 && wc > 0.0) || (wa < 0.0 && wb < 0.0 && wc < 0.0);
            same && (wa * a.x + wb * b.x + wc * c.x) / (wa + wb + wc) > 0.0
        })
        .count();
    crossings % 2 == 1
}

/// The barycentric weights of the point of triangle abc nearest `p`
/// (Ericson, Real-Time Collision Detection §5.1.5).
pub(crate) fn nearest_weights(p: Vector, a: Vector, b: Vector, c: Vector) -> [f32; 3] {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return [0.0, 1.0, 0.0];
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return [1.0 - v, v, 0.0];
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return [0.0, 0.0, 1.0];
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return [1.0 - w, 0.0, w];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return [0.0, 1.0 - w, w];
    }
    let total = va + vb + vc;
    if total.abs() <= TINY {
        return [1.0, 0.0, 0.0];
    }
    let (v, w) = (vb / total, vc / total);
    [1.0 - v - w, v, w]
}
