//! A Follow Animation that follows another cloth's surface
//! (`follow_extension.rs`): a skin layer on a body simulated beside it
//! (a solid of flesh). Each point of the layer is bound at the start to
//! the body's triangle nearest it, by where on the triangle it lies and
//! how far off it along the normal. Each frame the cloth world gives the
//! body's points where the frame starts and their velocities
//! (`ClothExtension::frame_reading`); the body's surface through the
//! frame is that, moved on by the velocities.
//!
//! The pull has two parts. Along the surface's normal the layer keeps
//! its distance from the surface under it, found afresh each frame (the
//! nearest triangle to where the point is), so it rides out and in with
//! the body wherever it has slid to. Along the surface it is pulled back
//! to the place it was bound to, by the share `1 - slide`: at slide 1 it
//! is free to slide over the body and bunch up.
//!
//! The cloth world steps a body before the layers that read it
//! (`cloth_world::step_order`), so the layer reads where the body ends
//! the frame. Only in a loop of cloths following each other is one read
//! at the frame's start, and it follows that body's changes of speed a
//! frame late. The layer doesn't push back on the body.
//!
//! Operandi's own code.

use rapier3d::math::Vector;
use serde::{Deserialize, Serialize};

use crate::cloth::{ClothFrame, ClothId};
use crate::error::{PhysicsError, Result};
use crate::follow_bones::{frame, nearest_weights};
use crate::setup::Vec3;

/// The surface a layer follows: another cloth of the same world.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FollowSurface {
    /// The cloth followed.
    pub cloth: ClothId,
    /// Its mesh's triangles (by its point numbers).
    pub triangles: Vec<[u32; 3]>,
    /// Its mesh points where the simulation starts, world space.
    pub rest: Vec<Vec3>,
}

impl FollowSurface {
    pub(crate) fn validate(&self, id: u64) -> Result<()> {
        let bad = |m: &str| {
            Err(PhysicsError::InvalidSetup(format!(
                "cloth {id}: follow surface: {m}"
            )))
        };
        if self.cloth.0 == id {
            return bad("a cloth can't follow its own surface");
        }
        if self.triangles.is_empty() || self.rest.is_empty() {
            return bad("the surface needs triangles and points");
        }
        if self
            .triangles
            .iter()
            .flatten()
            .any(|&v| v as usize >= self.rest.len())
        {
            return bad("a triangle names a point the surface hasn't");
        }
        if !self.rest.iter().flatten().all(|v| v.is_finite()) {
            return bad("a surface point isn't finite");
        }
        Ok(())
    }
}

/// A layer point bound to the surface.
#[derive(Clone, Debug)]
pub(crate) struct Bound {
    triangle: u32,
    weights: [f32; 3],
    /// Its offset from the triangle in the triangle's frame at the start.
    offset: Vector,
}

/// Each of `points` (the layer's mesh points at the start) bound to the
/// triangle of `surface` nearest it.
pub(crate) fn bind(points: &[Vector], surface: &FollowSurface) -> Vec<Bound> {
    let rest: Vec<Vector> = surface.rest.iter().map(|&p| p.into()).collect();
    (points.iter())
        .map(|&p| {
            let (t, weights, _) = nearest(p, &rest, &surface.triangles);
            let [a, b, c] = surface.triangles[t].map(|j| rest[j as usize]);
            let on = a * weights[0] + b * weights[1] + c * weights[2];
            Bound {
                triangle: t as u32,
                weights,
                offset: frame(a, b, c).transpose() * (p - on),
            }
        })
        .collect()
}

/// The surface through one frame, as read where the frame started.
pub(crate) struct Moving {
    start: Vec<Vector>,
    /// Each point's velocity, metres per second, when its end isn't known.
    velocity: Vec<Vector>,
    /// How far each point moves over the frame, when its end is known.
    run: Vec<Vector>,
    /// How long the frame is, seconds; known from the first substep.
    seconds: f32,
    /// Per layer point, the triangle nearest where it was when the frame
    /// started.
    under: Vec<u32>,
}

impl Moving {
    /// The surface of the body at the frame's `start` and, when it has
    /// stepped already, its `end`, with the triangle under each of
    /// `layer` (the layer's points where the frame starts); `None` when
    /// the body doesn't have the surface's points.
    pub(crate) fn of(
        surface: &FollowSurface,
        (read, end): (&ClothFrame, Option<&ClothFrame>),
        layer: &[Vector],
    ) -> Option<Moving> {
        let n = surface.rest.len();
        if read.positions.len() < n || read.velocities.len() < n {
            return None;
        }
        let start: Vec<Vector> = read.positions[..n].iter().map(|&p| p.into()).collect();
        let (velocity, run) = match end.filter(|e| e.positions.len() >= n) {
            Some(e) => {
                let run = (e.positions[..n].iter().zip(&start))
                    .map(|(&b, &a)| Vector::from(b) - a)
                    .collect();
                (Vec::new(), run)
            }
            None => (
                read.velocities[..n].iter().map(|&v| v.into()).collect(),
                Vec::new(),
            ),
        };
        let under = (layer.iter())
            .map(|&p| nearest(p, &start, &surface.triangles).0 as u32)
            .collect();
        Some(Moving {
            start,
            velocity,
            run,
            seconds: 0.0,
            under,
        })
    }

    /// Learns the frame's length from a substep of `h` seconds ending
    /// `t` through it, the first time.
    pub(crate) fn time(&mut self, h: f32, t: f32) {
        if self.seconds <= 0.0 && t > 0.0 {
            self.seconds = h / t;
        }
    }

    fn at(&self, j: u32, t: f32) -> Vector {
        let j = j as usize;
        match self.run.get(j) {
            Some(run) => self.start[j] + *run * t,
            None => self.start[j] + self.velocity[j] * (t * self.seconds),
        }
    }

    fn corners(&self, surface: &FollowSurface, triangle: u32, t: f32) -> [Vector; 3] {
        surface.triangles[triangle as usize].map(|j| self.at(j, t))
    }

    /// Where bound point `b` would be `t` through the frame if it hadn't
    /// slid.
    pub(crate) fn bound_place(&self, surface: &FollowSurface, b: &Bound, t: f32) -> Vector {
        let [a, bb, c] = self.corners(surface, b.triangle, t);
        let on = a * b.weights[0] + bb * b.weights[1] + c * b.weights[2];
        on + frame(a, bb, c) * b.offset
    }

    /// For layer point `i` at `x`, `t` through the frame: the surface's
    /// normal under it and how far it should move along that normal to
    /// keep its distance from the surface (`b`'s offset along the normal).
    pub(crate) fn normal_gap(
        &self,
        surface: &FollowSurface,
        (i, b): (usize, &Bound),
        x: Vector,
        t: f32,
    ) -> Option<(Vector, f32)> {
        let triangle = *self.under.get(i)?;
        let [a, bb, c] = self.corners(surface, triangle, t);
        let n = (bb - a).cross(c - a).normalize_or_zero();
        if n == Vector::ZERO {
            return None;
        }
        let w = nearest_weights(x, a, bb, c);
        let on = a * w[0] + bb * w[1] + c * w[2];
        let want = b.offset.z;
        Some((n, want - n.dot(x - on)))
    }
}

/// The triangle of `triangles` over `points` nearest `p`: its index, the
/// weights of the nearest point and its distance.
fn nearest(p: Vector, points: &[Vector], triangles: &[[u32; 3]]) -> (usize, [f32; 3], f32) {
    (triangles.iter().enumerate())
        .map(|(t, tri)| {
            let [a, b, c] = tri.map(|j| points[j as usize]);
            let w = nearest_weights(p, a, b, c);
            let q = a * w[0] + b * w[1] + c * w[2];
            (t, w, (q - p).length())
        })
        .min_by(|x, y| x.2.total_cmp(&y.2))
        .unwrap_or((0, [1.0, 0.0, 0.0], f32::MAX))
}
