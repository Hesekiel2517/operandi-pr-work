//! Bounce (restitution) for the AVBD solver. AVBD itself only finds where
//! bodies come to rest, so a contact would lose its approach speed. Before
//! each substep's position solve, every point that will meet within the
//! substep faster than a small threshold leaves at `restitution` times that
//! speed, through an impulse along its normal, as in the velocity pass of
//! position based dynamics (Müller et al., "Detailed Rigid Body Simulation
//! with Extended Position Based Dynamics", 2020, section 3.6). Points are
//! visited in pair order, so the result is the same everywhere.
//!
//! The pass repeats ([`MAX_PASSES`]) until nothing changes, and a point
//! counts the fastest it has come in so far. So a bounce that sets a
//! neighbour moving is passed on along a row of touching bodies one
//! collision at a time, as in Newton's cradle. (Bouncing after the solve,
//! as before, couldn't do that: the solve had already pushed the whole row
//! along together, and the middle balls moved off with the last one.)
//!
//! *Provisional* (PHYS-Q10): the pair's restitution is the average of both
//! colliders' (Rapier's default rule), and the threshold is the speed
//! gravity adds in two substeps, so resting bodies don't jitter.

use parry3d::math::{Matrix, Rotation, Vector};

use crate::avbd_contacts::Pair;

/// Most passes over the bouncing points in one substep: enough for a
/// row of this many touching bodies in the worst order.
const MAX_PASSES: usize = 16;
/// A change of speed below this (m/s) doesn't need another pass.
const SETTLED: f32 = 1.0e-4;

/// A body as the bounce sees it, at the end of the substep.
pub(crate) struct Moving {
    /// Rotation (points are measured from the centre of mass).
    pub q: Rotation,
    pub v: Vector,
    pub w: Vector,
    /// Zero for bodies the solver doesn't move.
    pub inv_mass: f32,
    /// In world axes.
    pub inv_inertia: Matrix,
}

/// How fast each point of each bouncy pair closes in (negative) or opens
/// up, metres per second, along its normal. Empty for a pair that doesn't
/// bounce, so a scene without bounce costs nothing.
pub(crate) fn normal_speeds(pairs: &[Pair], bodies: &[Moving]) -> Vec<Vec<f32>> {
    pairs
        .iter()
        .map(|pair| {
            if pair.restitution <= 0.0 {
                return Vec::new();
            }
            let (a, b) = ends(pair, bodies);
            pair.points
                .iter()
                .map(|p| {
                    let (ra, rb) = (a.q * p.r_a, b.q * p.r_b);
                    p.basis[0].dot(relative(a, b, ra, rb))
                })
                .collect()
        })
        .collect()
}

/// Gives every point that meets this substep (`h` seconds) faster than
/// `threshold` its bounce. `before` is [`normal_speeds`] at the start of
/// the substep.
pub(crate) fn bounce(
    pairs: &[Pair],
    before: &[Vec<f32>],
    bodies: &mut [Moving],
    threshold: f32,
    h: f32,
) {
    let mut fastest: Vec<Vec<f32>> = before.to_vec();
    for _ in 0..MAX_PASSES {
        let mut biggest = 0.0_f32;
        for (pair, fastest) in pairs.iter().zip(&mut fastest) {
            if fastest.is_empty() {
                continue;
            }
            let hit = Hit { threshold, h };
            for (p, came_in) in pair.points.iter().zip(fastest.iter_mut()) {
                biggest = biggest.max(hit.bounce_point(pair, p, came_in, bodies));
            }
        }
        if biggest < SETTLED {
            break;
        }
    }
}

/// The substep's bounce settings.
struct Hit {
    /// Slower approaches don't bounce, m/s.
    threshold: f32,
    /// Seconds per substep.
    h: f32,
}

impl Hit {
    /// One point's bounce: how much it changed the speed along the normal.
    /// `came_in` is the fastest it has closed in so far, and is updated. A
    /// point bounces while it pushes, or when the gap it started the
    /// substep with closes within it at its speed now (a ball another one
    /// just set moving).
    fn bounce_point(
        &self,
        pair: &Pair,
        p: &crate::avbd_contacts::Point,
        came_in: &mut f32,
        bodies: &mut [Moving],
    ) -> f32 {
        let [ia, ib] = pair.bodies.map(|b| b as usize);
        let n = p.basis[0];
        let (a, b) = (&bodies[ia], &bodies[ib]);
        let (ra, rb) = (a.q * p.r_a, b.q * p.r_b);
        let now = n.dot(relative(a, b, ra, rb));
        let meets = p.lambda.x < 0.0 || p.c0.x + now * self.h <= 0.0;
        if !meets {
            return 0.0;
        }
        *came_in = came_in.min(now);
        if *came_in > -self.threshold {
            return 0.0;
        }
        apply(pair, p, *came_in, now, bodies)
    }
}

/// Pushes a point's bodies apart so it leaves at the pair's restitution
/// times `came_in`; returns the change of speed.
fn apply(
    pair: &Pair,
    p: &crate::avbd_contacts::Point,
    came_in: f32,
    now: f32,
    bodies: &mut [Moving],
) -> f32 {
    let [ia, ib] = pair.bodies.map(|b| b as usize);
    let n = p.basis[0];
    let (a, b) = (&bodies[ia], &bodies[ib]);
    let (ra, rb) = (a.q * p.r_a, b.q * p.r_b);
    let wanted = -pair.restitution * came_in;
    let change = wanted - now;
    if change <= 0.0 {
        return 0.0;
    }
    let (ca, cb) = (ra.cross(n), rb.cross(n));
    let resistance =
        a.inv_mass + b.inv_mass + ca.dot(a.inv_inertia * ca) + cb.dot(b.inv_inertia * cb);
    if resistance <= 0.0 {
        return 0.0;
    }
    let impulse = n * (change / resistance);
    let a = &mut bodies[ia];
    a.v += impulse * a.inv_mass;
    a.w += a.inv_inertia * ra.cross(impulse);
    let b = &mut bodies[ib];
    b.v -= impulse * b.inv_mass;
    b.w -= b.inv_inertia * rb.cross(impulse);
    change
}

fn ends<'a>(pair: &Pair, bodies: &'a [Moving]) -> (&'a Moving, &'a Moving) {
    (
        &bodies[pair.bodies[0] as usize],
        &bodies[pair.bodies[1] as usize],
    )
}

/// The velocity of A's point against B's.
fn relative(a: &Moving, b: &Moving, ra: Vector, rb: Vector) -> Vector {
    (a.v + a.w.cross(ra)) - (b.v + b.w.cross(rb))
}
