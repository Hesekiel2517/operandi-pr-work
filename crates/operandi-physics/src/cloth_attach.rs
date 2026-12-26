//! Cloth, rope and soft-body points attached to bodies
//! (`ClothDesc::attachments`): a rope tied to a crane hook and a load, a
//! flag on a pole, a sail on a boat, a soft ball glued to a stick.
//!
//! An attached point keeps its place on the body: its place in the body's
//! frame at the start frame. On a body the cloth can't move (static,
//! kinematic, or a dynamic one it doesn't carry this frame) the point is
//! put there every substep, like a pinned point on its pin frame. On a
//! dynamic body the pull goes both ways. The point weighs as much as the
//! body while the springs are solved, so a light rope can't stretch away
//! from a heavy load (a chain of light points pulling on a heavy end
//! barely holds it). Every substep the point starts on the body; how far
//! the springs and contacts then move it is how far the body has to
//! follow, and the body takes the impulse that moves it there at the
//! point (`Carried::take_push`, as for cloth that pushes a body,
//! `cloth_couple.rs`). At the end of the frame the solver's body is moved
//! to where the cloth left it.
//!
//! Own design. One thread, attachments in order: the same input gives the
//! same bits.

use parry3d::math::Vector;

use crate::carry::Afloat;
use crate::cloth::ClothDesc;
use crate::rapier_solver::rapier_pose;
use crate::results::FrameState;
use crate::setup::{BodyId, BodyKind, SimSetup};

/// Shorter than this a pull counts as none.
const TINY: f32 = 1.0e-9;

/// One attached point as the cloth world keeps it.
#[derive(Clone, Debug)]
pub(crate) struct Attached {
    pub point: u32,
    pub body: BodyId,
    /// Its place in the body's frame (about the body's origin).
    pub local: Vector,
    /// Whether the body is dynamic, so the pull goes both ways.
    pub dynamic: bool,
    /// The body's mass as this cloth sees it, kg (0 when it isn't
    /// dynamic): times [`Attached::share`]'s count of cloths.
    pub mass: f32,
    /// 1 over how many cloths are attached to the body. The cloths step
    /// one after another from the same start, and each moved the body as
    /// if it hung there alone: with several leaves round one core, they
    /// all corrected the same sag and threw the core off together. Each
    /// now gives its share, and sees the body that much heavier.
    pub share: f32,
}

/// Every attached point of `desc`, with its place on its body at the
/// start; `mass_of` gives a dynamic body's mass.
pub(crate) fn attached(
    desc: &ClothDesc,
    setup: &SimSetup,
    mass_of: impl Fn(BodyId) -> f32,
) -> Vec<Attached> {
    let mut out = Vec::new();
    for a in &desc.attachments {
        let Some(body) = setup.bodies.iter().find(|b| b.id == a.body) else {
            continue;
        };
        let start = rapier_pose(body.start_pose);
        let dynamic = body.kind == BodyKind::Dynamic;
        let mass = if dynamic { mass_of(a.body) } else { 0.0 };
        let sharing = (setup.cloths.iter())
            .filter(|c| {
                c.attachments
                    .iter()
                    .any(|t| t.body == a.body && !t.points.is_empty())
            })
            .count()
            .max(1) as f32;
        for &point in &a.points {
            let Some(p) = desc.points.get(point as usize) else {
                continue;
            };
            out.push(Attached {
                point,
                body: a.body,
                local: start.inverse().transform_point(Vector::from_array(*p)),
                dynamic: dynamic && mass > 0.0,
                mass: mass * sharing,
                share: 1.0 / sharing,
            });
        }
    }
    out.sort_by_key(|a| a.point);
    out.dedup_by_key(|a| a.point);
    out
}

/// A body's mass from its mass setting and its colliders' shapes.
pub(crate) fn body_mass<'a>(
    spec: crate::setup::MassSpec,
    shapes: impl Iterator<Item = &'a rapier3d::parry::shape::SharedShape>,
) -> f32 {
    match spec {
        crate::setup::MassSpec::Mass(kg) => kg,
        crate::setup::MassSpec::Density(rho) => shapes.map(|s| s.mass_properties(rho).mass()).sum(),
    }
}

/// The inverse masses the springs see: an attached point on a body the
/// cloth can't move holds still (0), one on a dynamic body weighs the
/// point and the body together.
pub(crate) fn weigh(attached: &[Attached], mass: &[f32], inv_mass: &mut [f32]) {
    for a in attached {
        let i = a.point as usize;
        if i >= inv_mass.len() {
            continue;
        }
        inv_mass[i] = if a.dynamic {
            1.0 / (mass[i] + a.mass).max(TINY)
        } else {
            0.0
        };
    }
}

/// Puts every attached point on its body `t` through the frame from
/// `before` to `now` (`posed` has the bodies there when the cloth carries
/// some) and returns those places; a body that isn't in the frame leaves
/// its point as it is (`None`).
pub(crate) fn snap(
    attached: &[Attached],
    posed: Option<&FrameState>,
    (before, now): (&FrameState, &FrameState),
    t: f32,
    x: &mut [Vector],
) -> Vec<Option<Vector>> {
    attached
        .iter()
        .map(|a| {
            let pose = match posed {
                Some(state) => rapier_pose(state.body(a.body)?.pose),
                None => {
                    let b = now.body(a.body)?;
                    crate::particle_world::blend(before.body(a.body).unwrap_or(b), b, t)
                }
            };
            let at = pose.transform_point(a.local);
            if let Some(p) = x.get_mut(a.point as usize) {
                *p = at;
            }
            Some(at)
        })
        .collect()
}

/// The springs and contacts have moved the points this substep of `dt`
/// seconds (from `prev`): each dynamic body the cloth carries takes, at
/// its attached points, the impulse that makes the body there move as the
/// point moved, and is moved onto them (on average, when it has several).
/// A body the cloth doesn't carry keeps its point instead. The spring
/// solve already moved the point as heavy as point and body together, so
/// the body taking the point's motion is the two moving as one.
pub(crate) fn pull(
    attached: &[Attached],
    anchors: &[Option<Vector>],
    afloat: &mut Afloat,
    (dt, prev): (f32, &[Vector]),
    x: &mut [Vector],
) {
    let mut gaps = vec![(Vector::ZERO, 0u32); afloat.carried.len()];
    for (a, anchor) in attached.iter().zip(anchors) {
        let i = a.point as usize;
        let (Some(anchor), Some(p)) = (*anchor, x.get(i).copied()) else {
            continue;
        };
        let carried = a.dynamic.then(|| afloat.holding(a.body)).flatten();
        let Some(n) = carried else {
            x[i] = anchor;
            continue;
        };
        gaps[n].0 += (p - anchor) * a.share;
        gaps[n].1 += 1;
        let arm = anchor - afloat.com[n];
        let (v, w) = afloat.carried[n].velocity();
        let off = (p - prev[i]) / dt - (v + w.cross(arm));
        let speed = off.length();
        if speed <= TINY || !off.is_finite() {
            continue;
        }
        let m = afloat.carried[n].mover();
        let lever = arm.cross(off / speed);
        let light = 1.0 / m.mass.max(TINY) + lever.dot(m.inertia.inverse() * lever);
        if !(light.is_finite() && light > 0.0) {
            continue;
        }
        let impulse = off / light * a.share;
        afloat.carried[n].take_push(impulse, arm.cross(impulse), dt);
    }
    for (n, (gap, count)) in gaps.into_iter().enumerate() {
        if count > 0 {
            afloat.settle(n, gap / count as f32, dt);
        }
    }
}

/// Whether the cloth is attached to `body`: then it doesn't meet that
/// body at all. The two move as one; a cloth pushed out of the body it is
/// tied to (leaves round a lettuce core start inside it) pulled the body
/// after it through the ties, so the pair pushed itself along.
pub(crate) fn tied_to(attached: &[Attached], body: BodyId) -> bool {
    attached.iter().any(|a| a.body == body)
}

/// Two attached points and the most the cloth lets them be apart.
pub(crate) type Span = (u32, u32, f32);

/// Every pair of points attached to two different bodies, with how far
/// apart they are along the cloth at rest: `along(p)` gives the rest
/// distance along the cloth from point `p` to every point.
pub(crate) fn spans(attached: &[Attached], along: impl Fn(u32) -> Vec<f32>) -> Vec<Span> {
    let mut out = Vec::new();
    for (k, a) in attached.iter().enumerate() {
        let far = along(a.point);
        for b in &attached[k + 1..] {
            let most = far.get(b.point as usize).copied().unwrap_or(f32::INFINITY);
            if b.body != a.body && most.is_finite() {
                out.push((a.point, b.point, most));
            }
        }
    }
    out
}

/// Keeps every pair of attached points no farther apart than the cloth
/// between them is long, moving each by its inverse mass `w` (one on a
/// body the cloth can't move doesn't move). A light rope can't stretch
/// away from a heavy load in a substep's few projections; this way the
/// load's point is held at the rope's length and the load follows it.
pub(crate) fn limit(spans: &[Span], w: &[f32], x: &mut [Vector]) {
    for &(a, b, most) in spans {
        let (a, b) = (a as usize, b as usize);
        let ws = w[a] + w[b];
        if ws <= 0.0 {
            continue;
        }
        let d = x[b] - x[a];
        let dist = d.length();
        if dist > most && dist > TINY {
            let over = (dist - most) / dist;
            x[a] += d * (over * w[a] / ws);
            x[b] -= d * (over * w[b] / ws);
        }
    }
}
