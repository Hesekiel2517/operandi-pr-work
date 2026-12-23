//! Cloth, ropes and soft bodies push the rigid bodies they touch
//! (`ClothDesc::push_bodies`): a sheet that lands on a light box nudges
//! it, a soft ball knocks a stack over, a rope pulls on what it lies on.
//!
//! The rigid solver steps a frame first, as if there were no cloth. While
//! the cloth then steps through the frame, each dynamic body near it is
//! carried as for liquid and sand (`carry.rs`, `mpm_couple.rs`): it follows
//! the solver's path plus what the cloth has pushed it off that path so
//! far, and what it rests on holds it. Every substep, each contact that
//! moves a cloth point out of a carried body (and the friction that drags
//! it along) gives the point momentum, its mass times how far the contact
//! moved it over the substep; the body takes the opposite. At the end of
//! the frame the solver's body is moved to where the cloth left it.
//!
//! The points are still pushed all the way out, as off a body that doesn't
//! give way, so cloth never sinks into a light body. What the body takes
//! is capped so that it moves off no faster than the cloth came at it
//! ([`Reaction::hand_over`]): a body heavier than the cloth touching it
//! takes the whole reaction; a lighter one is carried along at the
//! cloth's speed instead of being thrown off. What a light body doesn't
//! take stays with the points as speed towards it (not as overlap), so
//! nothing is lost: the next substep they meet it again, and over a few
//! substeps cloth and body share the momentum as in an inelastic hit, or
//! a body held by the ground takes the cloth's full weight.
//!
//! Own design. One thread, contacts in point order: the same input gives
//! the same bits.

use parry3d::math::Vector;
use rapier3d::parry::bounding_volume::{Aabb, BoundingVolume};

use super::ClothWorld;
use crate::carry::Afloat;
use crate::cloth::{ClothDesc, ClothFrame};
use crate::mpm_world::Mover;
use crate::mpm_world::couple::{Carried, wake_impulse};
use crate::rapier_solver::rapier_pose;
use crate::results::FrameState;
use crate::setup::BodyId;

/// Shorter than this a push counts as none.
const TINY: f32 = 1.0e-12;
/// A body this many thicknesses past where the cloth may get to still
/// counts as near.
const REACH_THICKNESSES: f32 = 4.0;

/// What a cloth's contacts did to the carried bodies over one substep.
pub(crate) struct Reaction {
    /// Per collider of the cloth world, the carried body it is part of.
    of: Vec<Option<usize>>,
    /// Per carried body: the momentum the cloth took from it (kg m/s) and
    /// its moment about the body's centre of mass, and the summed mass of
    /// the cloth it met times how readily the body gives way there.
    push: Vec<Vector>,
    spin: Vec<Vector>,
    give: Vec<f32>,
    /// Per contact: the carried body, the cloth point and the momentum
    /// the point gained.
    gains: Vec<(usize, usize, Vector)>,
}

impl Reaction {
    /// Nothing yet, for colliders whose bodies are `bodies` (in the cloth
    /// world's order).
    pub fn new(afloat: &Afloat, bodies: impl Iterator<Item = BodyId>) -> Reaction {
        let n = afloat.carried.len();
        Reaction {
            of: bodies.map(|b| afloat.holding(b)).collect(),
            push: vec![Vector::ZERO; n],
            spin: vec![Vector::ZERO; n],
            give: vec![0.0; n],
            gains: Vec::new(),
        }
    }

    /// Whether collider `ci` is part of a carried body.
    pub fn carries(&self, ci: usize) -> bool {
        self.of.get(ci).copied().flatten().is_some()
    }

    /// Collider `ci` gave each of `points` (index, momentum) at `at`, of
    /// `mass` kg in all there, the momentum it gained.
    pub fn add(
        &mut self,
        afloat: &Afloat,
        ci: usize,
        at: Vector,
        points: &[(usize, Vector)],
        mass: f32,
    ) {
        let Some(Some(n)) = self.of.get(ci).copied() else {
            return;
        };
        let gained: Vector = points.iter().map(|p| p.1).sum();
        let speed = gained.length();
        if speed <= TINY || !gained.is_finite() {
            return;
        }
        self.gains.extend(points.iter().map(|&(i, g)| (n, i, g)));
        let m = afloat.carried[n].mover();
        let arm = at - afloat.com[n];
        let lever = arm.cross(gained / speed);
        let light = 1.0 / m.mass.max(TINY) + lever.dot(m.inertia.inverse() * lever);
        self.push[n] -= gained;
        self.spin[n] -= arm.cross(gained);
        if light.is_finite() {
            self.give[n] += mass * light;
        }
    }

    /// The substep of `dt` seconds is over: each body takes what the cloth
    /// gave it, and every carried body moves on. A body that gives way
    /// more readily than the cloth it met (`give` above 1) takes only as
    /// much as moves it off at the cloth's own speed; the rest goes back
    /// to the points as speed towards it, by moving their start of the
    /// substep `prev` (their velocity is `(x - prev) / dt`).
    pub fn hand_over(self, afloat: &mut Afloat, dt: f32, mass: &[f32], prev: &mut [Vector]) {
        let share: Vec<f32> = self.give.iter().map(|g| 1.0 / g.max(1.0)).collect();
        for (n, c) in afloat.carried.iter_mut().enumerate() {
            if self.push[n] == Vector::ZERO {
                continue;
            }
            c.take_push(self.push[n] * share[n], self.spin[n] * share[n], dt);
        }
        for (n, i, gained) in self.gains {
            if share[n] < 1.0 && mass[i] > 0.0 {
                prev[i] += gained * ((1.0 - share[n]) * dt / mass[i]);
            }
        }
        afloat.move_on(dt);
    }
}

impl ClothWorld {
    /// The impulse in a frame that wakes `m`.
    pub(crate) fn wakes_at(&self, m: &Mover) -> f32 {
        wake_impulse(m, self.gravity.length(), self.frame_seconds)
    }

    /// The movers `cloth` may reach this frame, when it pushes bodies.
    pub(super) fn carry(
        &self,
        desc: &ClothDesc,
        cloth: &ClothFrame,
        (before, now): (&FrameState, &FrameState),
        movers: &[Mover],
    ) -> Afloat {
        if !(desc.push_bodies && desc.collide) || movers.is_empty() || cloth.positions.is_empty() {
            return Afloat::default();
        }
        let (mut lo, mut hi) = (Vector::INFINITY, Vector::NEG_INFINITY);
        let mut fastest = 0.0f32;
        for (p, v) in cloth.positions.iter().zip(&cloth.velocities) {
            let p = Vector::from_array(*p);
            (lo, hi) = (lo.min(p), hi.max(p));
            fastest = fastest.max(Vector::from_array(*v).length());
        }
        let seconds = self.frame_seconds;
        let fall = self.gravity.length() * desc.gravity_scale.abs() * seconds;
        let reach = 2.0 * (fastest + fall) * seconds + REACH_THICKNESSES * desc.thickness;
        let around = Aabb::new(lo, hi).loosened(reach);
        let near = |m: &&Mover| {
            self.colliders.iter().any(|c| {
                m.members.contains(&c.body)
                    && [before, now].into_iter().any(|f| {
                        f.body(c.body).is_some_and(|b| {
                            let pose = rapier_pose(b.pose) * c.offset;
                            c.shape.compute_aabb(&pose).intersects(&around)
                        })
                    })
            })
        };
        let carried: Vec<Carried> = (movers.iter().filter(near))
            .filter_map(|m| {
                let wakes_at = self.wakes_at(m);
                Carried::begin(m.clone(), (before, now), seconds, wakes_at)
            })
            .collect();
        Afloat::new(carried)
    }
}
