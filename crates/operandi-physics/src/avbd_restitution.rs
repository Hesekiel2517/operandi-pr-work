//! Bounce (restitution) for the AVBD solver. AVBD itself only finds where
//! bodies come to rest, so a contact loses its approach speed; this puts
//! the bounce back after each substep, as the velocity pass of position
//! based dynamics does (Müller et al., "Detailed Rigid Body Simulation with
//! Extended Position Based Dynamics", 2020, section 3.6): every touching
//! point that came in faster than a small threshold leaves at `restitution`
//! times that speed, through an impulse along its normal. Points are
//! visited in pair order, one pass, so the result is the same everywhere.
//!
//! *Provisional* (PHYS-Q10): the pair's restitution is the average of both
//! colliders' (Rapier's default rule), and the threshold is the speed
//! gravity adds in two substeps, so resting bodies don't jitter.

use parry3d::math::{Matrix, Rotation, Vector};

use crate::avbd_contacts::Pair;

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

/// Gives every pushing point that came in faster than `threshold` its
/// bounce. `before` is [`normal_speeds`] at the start of the substep.
pub(crate) fn bounce(pairs: &[Pair], before: &[Vec<f32>], bodies: &mut [Moving], threshold: f32) {
    for (pair, before) in pairs.iter().zip(before) {
        if before.is_empty() {
            continue;
        }
        let [ia, ib] = pair.bodies.map(|b| b as usize);
        for (p, &came_in) in pair.points.iter().zip(before) {
            if p.lambda.x >= 0.0 || came_in > -threshold {
                continue;
            }
            let n = p.basis[0];
            let (a, b) = (&bodies[ia], &bodies[ib]);
            let (ra, rb) = (a.q * p.r_a, b.q * p.r_b);
            let now = n.dot(relative(a, b, ra, rb));
            let wanted = -pair.restitution * came_in;
            let change = wanted - now;
            if change <= 0.0 {
                continue;
            }
            let (ca, cb) = (ra.cross(n), rb.cross(n));
            let resistance =
                a.inv_mass + b.inv_mass + ca.dot(a.inv_inertia * ca) + cb.dot(b.inv_inertia * cb);
            if resistance <= 0.0 {
                continue;
            }
            let impulse = n * (change / resistance);
            let a = &mut bodies[ia];
            a.v += impulse * a.inv_mass;
            a.w += a.inv_inertia * ra.cross(impulse);
            let b = &mut bodies[ib];
            b.v -= impulse * b.inv_mass;
            b.w -= b.inv_inertia * rb.cross(impulse);
        }
    }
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
