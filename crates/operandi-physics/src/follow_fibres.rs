//! Muscle fibres inside a Follow Animation (`follow_extension.rs`): a
//! muscle's line from its start to its end, once per frame, and how hard
//! it fires. The flesh round the line is bound at the start by where
//! along the line it lies and how far off it, and pulled each substep
//! toward that place on the line as it is now. When the muscle fires its
//! fibres shorten: the flesh along it is drawn toward the middle of the
//! line and, keeping its volume, pushed out round it. The pull is only
//! as strong as the firing: a relaxed muscle leaves the flesh free to
//! jiggle. A muscle that only
//! changes shape (a Follow bone) pushes the flesh; a fibre pulls it
//! along the muscle as well, the way a flexed muscle gathers the flesh
//! of a limb.
//!
//! Operandi's own code.

use rapier3d::math::Vector;
use serde::{Deserialize, Serialize};

use crate::error::{PhysicsError, Result};
use crate::setup::Vec3;

/// Shorter than this a line has no direction.
const TINY: f32 = 1.0e-9;

/// One muscle's fibres: its line and its firing, once per whole frame
/// from the Follow's first frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FollowFibre {
    /// Per whole frame, the line's start and end, world space.
    pub ends: Vec<[Vec3; 2]>,
    /// Per whole frame, how hard the muscle fires, 0 to 1.
    pub firing: Vec<f32>,
    /// How far from the line the fibres reach, metres.
    pub reach: f32,
    /// How much a fully fired fibre shortens, as a share of its length
    /// (0 to 0.9).
    pub contraction: f32,
    /// How fast the fibres pull the flesh to its place, cycles per
    /// second.
    pub frequency: f32,
}

impl FollowFibre {
    pub(crate) fn validate(&self, id: u64, frames: usize) -> Result<()> {
        let bad = |m: &str| {
            Err(PhysicsError::InvalidSetup(format!(
                "cloth {id}: follow fibre: {m}"
            )))
        };
        if self.ends.len() != frames || self.firing.len() != frames {
            return bad("a fibre has a line and a firing for every frame of the follow");
        }
        if !self.ends.iter().flatten().flatten().all(|v| v.is_finite()) {
            return bad("a fibre end isn't finite");
        }
        if !self.firing.iter().all(|f| f.is_finite()) {
            return bad("a firing isn't finite");
        }
        if !(self.reach.is_finite() && self.reach > 0.0) {
            return bad("the reach is above 0");
        }
        if !(0.0..=0.9).contains(&self.contraction) {
            return bad("the contraction is between 0 and 0.9");
        }
        if !(self.frequency.is_finite() && self.frequency >= 0.0) {
            return bad("the frequency is 0 or more");
        }
        Ok(())
    }

    /// The line at frame index `k`: its start and its run to the end.
    fn line(&self, k: usize) -> (Vector, Vector) {
        let [a, b] = self.ends[k];
        let a: Vector = a.into();
        (a, Vector::from(b) - a)
    }

    /// Where a point bound at `along` and `off` sits at frame index `k`.
    fn place(&self, k: usize, along: f32, off: Vector) -> Vector {
        let d0 = self.line(0).1;
        let (a, d) = self.line(k);
        let squeeze = 1.0 - self.contraction * self.firing[k].clamp(0.0, 1.0);
        let along = 0.5 + (along - 0.5) * squeeze;
        // Shorter fibres keep their volume by growing round.
        let swell = 1.0 / squeeze.sqrt();
        a + d * along + turn(d0, d, off) * swell
    }
}

/// A cloth point the fibres of one muscle pull.
#[derive(Clone, Debug)]
pub(crate) struct Pulled {
    pub point: u32,
    fibre: u32,
    /// Where along the line it lies at the start, 0 to 1.
    along: f32,
    /// Its offset from the line at the start.
    off: Vector,
    /// How strongly: 1 on the line, easing to 0 at the reach.
    weight: f32,
}

/// The points of `rest` the `fibres` reach, in point order; a point
/// within reach of more than one goes to the nearest.
pub(crate) fn bind(rest: &[Vector], fibres: &[FollowFibre]) -> Vec<Pulled> {
    let mut out = Vec::new();
    for (i, &p) in rest.iter().enumerate() {
        let best = (fibres.iter().enumerate())
            .filter_map(|(f, fibre)| {
                let (a, d) = fibre.line(0);
                let len2 = d.length_squared();
                if len2 < TINY {
                    return None;
                }
                let along = (p - a).dot(d) / len2;
                if !(0.0..=1.0).contains(&along) {
                    return None;
                }
                let off = p - (a + d * along);
                let dist = off.length();
                (dist <= fibre.reach).then(|| (f, along, off, dist / fibre.reach))
            })
            .min_by(|x, y| x.3.total_cmp(&y.3));
        if let Some((f, along, off, share)) = best {
            out.push(Pulled {
                point: i as u32,
                fibre: f as u32,
                along,
                off,
                weight: 1.0 - share * share,
            });
        }
    }
    out
}

/// The pull on point `x` (whose substep began at `prev`) toward where
/// its fibre puts it `t` through the step between frame indices `k0` and
/// `k1`, which began at `t0`: an implicit damped spring, as Follow's own.
pub(crate) fn pull(
    p: &Pulled,
    fibres: &[FollowFibre],
    (k0, k1): (usize, usize),
    (t0, t): (f32, f32),
    (x, prev, h, damping): (Vector, Vector, f32, f32),
) -> Vector {
    let fibre = &fibres[p.fibre as usize];
    let at = |t: f32| {
        let (a, b) = (
            fibre.place(k0, p.along, p.off),
            fibre.place(k1, p.along, p.off),
        );
        a + (b - a) * t
    };
    // A relaxed muscle is soft: the fibres pull only as hard as it fires.
    let fire = |k: usize| fibre.firing[k].clamp(0.0, 1.0);
    let firing = fire(k0) + (fire(k1) - fire(k0)) * t;
    let om = std::f32::consts::TAU * fibre.frequency * (p.weight * firing).sqrt();
    if om <= 0.0 || h <= 0.0 {
        return Vector::ZERO;
    }
    let (to, from) = (at(t), at(t0));
    let a = om * om * h * h;
    let b = 2.0 * damping * om * h;
    ((to - x) * a + ((to - from) - (x - prev)) * b) / (1.0 + a + b)
}

/// `v` turned by the shortest turn that takes direction `from` to `to`
/// (Rodrigues), so a point's offset from the line turns with the line.
fn turn(from: Vector, to: Vector, v: Vector) -> Vector {
    let (f, t) = (from.normalize_or_zero(), to.normalize_or_zero());
    let axis = f.cross(t);
    let (sin, cos) = (axis.length(), f.dot(t));
    if sin < 1.0e-6 && cos >= 0.0 {
        return v;
    }
    if sin < 1.0e-6 {
        // Turned right round: half a turn about any line across it.
        let across = f.cross(Vector::X);
        let k = if across.length() > 1.0e-3 {
            across
        } else {
            f.cross(Vector::Y)
        };
        let k = k.normalize();
        return k * (2.0 * k.dot(v)) - v;
    }
    let k = axis / sin;
    v * cos + k.cross(v) * sin + k * k.dot(v) * (1.0 - cos)
}
