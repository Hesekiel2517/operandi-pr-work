//! Bonds on the Rapier solver (physics stage 8b): the pieces of a
//! shattered object move as one rigid compound until a hit breaks them
//! apart.
//!
//! Dynamic bodies joined by [`ConstraintKind::Bond`] constraints become one
//! Rapier body holding every piece's colliders; each piece keeps its frame
//! in that body (`BodySlot::local`). After every substep the contact force
//! on each piece (its contact impulses over the substep) loads the bonds
//! around it: a piece shares its force evenly among its bonds, and the
//! load reaches [`REACH`] bonds further, falling by [`FALLOFF`] per piece
//! it passes. A bond whose load passes its break force breaks for good.
//! When a compound falls apart into islands, every island but the one
//! holding its lowest piece moves to a new body that starts with the
//! velocity its points had. This is a provisional model of our own
//! (PHYS-Q19): a rigid compound carries no stress of its own, so only
//! hits break it, not its own weight.
//!
//! A bond to a static or kinematic body or to the world stays a fixed
//! joint (`rapier_joints.rs`), and breaks by its joint force.

use rapier3d::math::{Pose as RPose, Vector};
use rapier3d::prelude::{
    ColliderHandle, ImpulseJointHandle, PhysicsWorld, RigidBodyBuilder, RigidBodyHandle,
};
use serde::{Deserialize, Serialize};

use crate::constraint::{ConstraintDesc, ConstraintId, ConstraintKind};
use crate::rapier_solver::{BodySlot, rapier_pose};
use crate::setup::{BodyKind, Pose, SimSetup};

/// A bond's share of a hit falls by this much with each piece it passes.
pub(crate) const FALLOFF: f32 = 0.5;
/// How many pieces past the one it hits a hit still loads bonds.
pub(crate) const REACH: u32 = 3;

/// One bond inside a compound.
#[derive(Clone, Debug)]
pub(crate) struct BondSlot {
    pub id: ConstraintId,
    /// The two pieces, as indices into the solver's body slots.
    pub a: usize,
    pub b: usize,
    /// N; infinite when it never breaks.
    pub break_force: f32,
}

/// What of the bonds changes as the solver runs: it goes into snapshots.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct BondState {
    /// Each piece's body, frame in it and colliders, in body slot order.
    pub pieces: Vec<(RigidBodyHandle, Pose, Vec<ColliderHandle>)>,
    /// Per bond slot: still holding.
    pub alive: Vec<bool>,
    /// Per joint slot: its joint, body A and anchor on it (a joint follows
    /// a piece that breaks off; rapier_joints.rs `rehang_joints`).
    pub joints: Vec<(ImpulseJointHandle, RigidBodyHandle, Vector)>,
}

/// Whether the constraint becomes part of a compound rather than a joint.
pub(crate) fn is_compound_bond(c: &ConstraintDesc, setup: &SimSetup) -> bool {
    let dynamic = |id| {
        setup
            .bodies
            .binary_search_by_key(&id, |b| b.id)
            .is_ok_and(|i| setup.bodies[i].kind == BodyKind::Dynamic)
    };
    c.kind == ConstraintKind::Bond && dynamic(c.body_a) && c.body_b.is_some_and(dynamic)
}

/// The compound bonds of a normalised setup, and for every body the index
/// of the body whose Rapier body it shares: the lowest of its compound,
/// or itself.
pub(crate) fn compounds(setup: &SimSetup) -> (Vec<BondSlot>, Vec<usize>) {
    let index = |id| setup.bodies.binary_search_by_key(&id, |b| b.id).ok();
    let mut bonds = Vec::new();
    for c in &setup.constraints {
        if !is_compound_bond(c, setup) {
            continue;
        }
        let (Some(a), Some(b)) = (index(c.body_a), c.body_b.and_then(index)) else {
            continue;
        };
        bonds.push(BondSlot {
            id: c.id,
            a,
            b,
            break_force: c.break_limits().0,
        });
    }
    let alive = vec![true; bonds.len()];
    let roots = islands(setup.bodies.len(), &bonds, &alive);
    (bonds, roots)
}

/// For every piece, the lowest piece it is joined to by living bonds.
fn islands(count: usize, bonds: &[BondSlot], alive: &[bool]) -> Vec<usize> {
    let mut parent: Vec<usize> = (0..count).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    for (bond, _) in bonds.iter().zip(alive).filter(|(_, alive)| **alive) {
        let (ra, rb) = (find(&mut parent, bond.a), find(&mut parent, bond.b));
        // The lower index wins, so every root is its island's lowest piece.
        let (lo, hi) = (ra.min(rb), ra.max(rb));
        parent[hi] = lo;
    }
    (0..count).map(|i| find(&mut parent, i)).collect()
}

/// After a substep: loads the bonds with the pieces' contact forces and
/// `pulled`, what forces pull each piece apart from its compound (N, see
/// [`piece_strain`]), breaks the overloaded ones and splits compounds that
/// fell apart. Returns whether any bond broke.
pub(crate) fn break_bonds(
    world: &mut PhysicsWorld,
    slots: &mut [BodySlot],
    bonds: &[BondSlot],
    alive: &mut [bool],
    pulled: &[f32],
) -> bool {
    if !bonds
        .iter()
        .zip(alive.iter())
        .any(|(b, a)| *a && b.break_force.is_finite())
    {
        return false;
    }
    let mut forces = hit_forces(world, slots);
    for (f, p) in forces.iter_mut().zip(pulled) {
        *f += p;
    }
    if forces.iter().all(|&f| f <= 0.0) {
        return false;
    }
    let loads = loads(&forces, bonds, alive);
    let mut broke = false;
    for ((bond, alive), load) in bonds.iter().zip(alive.iter_mut()).zip(loads) {
        if *alive && load > bond.break_force {
            *alive = false;
            broke = true;
        }
    }
    if broke {
        split(world, slots, bonds, alive);
    }
    broke
}

/// Each piece's contact force over the last substep (N), from bodies other
/// than its own compound.
fn hit_forces(world: &PhysicsWorld, slots: &[BodySlot]) -> Vec<f32> {
    let dt = world.integration_parameters.dt.max(f32::MIN_POSITIVE);
    let mut forces = vec![0.0; slots.len()];
    for pair in world.contact_pairs() {
        if !pair.has_any_active_contact() {
            continue;
        }
        let (Some(c1), Some(c2)) = (
            world.colliders.get(pair.collider1),
            world.colliders.get(pair.collider2),
        ) else {
            continue;
        };
        if c1.parent() == c2.parent() {
            continue;
        }
        let force = pair.total_impulse_magnitude() / dt;
        for c in [c1, c2] {
            if let Ok(i) = slots.binary_search_by_key(&c.user_data, |s| u128::from(s.id.0)) {
                forces[i] += force;
            }
        }
    }
    without_weight(world, slots, &mut forces);
    forces
}

/// Takes out of each body's contact forces the part that only holds up
/// its weight, so a compound resting on something breaks only when hit:
/// every piece keeps the share of its force that its body's total force
/// has past its weight.
fn without_weight(world: &PhysicsWorld, slots: &[BodySlot], forces: &mut [f32]) {
    let gravity = world.gravity.length();
    let mut totals: Vec<(RigidBodyHandle, f32)> = Vec::new();
    for (slot, &f) in slots.iter().zip(forces.iter()) {
        match totals.iter_mut().find(|(h, _)| *h == slot.handle) {
            Some((_, total)) => *total += f,
            None => totals.push((slot.handle, f)),
        }
    }
    for (slot, f) in slots.iter().zip(forces.iter_mut()) {
        let Some(&(_, total)) = totals.iter().find(|(h, _)| *h == slot.handle) else {
            continue;
        };
        let weight = world.bodies.get(slot.handle).map_or(0.0, |b| b.mass()) * gravity;
        *f *= if total > 0.0 {
            ((total - weight) / total).max(0.0)
        } else {
            0.0
        };
    }
}

/// How hard forces pull each piece of a compound apart from the rest (N):
/// the piece's own push (`pushes[i]`, a velocity change over `h` for a
/// piece of `masses[i]` kg) less its share by mass of the whole
/// compound's. A force that pushes every piece alike (gravity, a far
/// wind) strains nothing; an explosion in the middle pulls them apart.
/// Pieces on a body of their own get 0.
pub(crate) fn piece_strain(
    slots: &[BodySlot],
    pushes: &[[f32; 3]],
    masses: &[f32],
    h: f32,
) -> Vec<f32> {
    let mut totals: Vec<(RigidBodyHandle, [f32; 3], f32, usize)> = Vec::new();
    for ((slot, p), &m) in slots.iter().zip(pushes).zip(masses) {
        let f = p.map(|v| v * m / h);
        match totals.iter_mut().find(|t| t.0 == slot.handle) {
            Some(t) => {
                t.1 = [t.1[0] + f[0], t.1[1] + f[1], t.1[2] + f[2]];
                t.2 += m;
                t.3 += 1;
            }
            None => totals.push((slot.handle, f, m, 1)),
        }
    }
    (slots.iter().zip(pushes).zip(masses))
        .map(|((slot, p), &m)| {
            let Some(&(_, total, mass, count)) = totals.iter().find(|t| t.0 == slot.handle) else {
                return 0.0;
            };
            if count < 2 || mass <= 0.0 {
                return 0.0;
            }
            let d = [0, 1, 2].map(|a| p[a] * m / h - total[a] * m / mass);
            (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
        })
        .collect()
}

/// Every bond's load (N) from the pieces' forces.
fn loads(forces: &[f32], bonds: &[BondSlot], alive: &[bool]) -> Vec<f32> {
    let mut around: Vec<Vec<usize>> = vec![Vec::new(); forces.len()];
    for (k, bond) in bonds.iter().enumerate().filter(|(k, _)| alive[*k]) {
        around[bond.a].push(k);
        around[bond.b].push(k);
    }
    let mut loads = vec![0.0; bonds.len()];
    let mut hops = vec![u32::MAX; forces.len()];
    let mut seen = Vec::new();
    for (hit, &force) in forces.iter().enumerate() {
        if force <= 0.0 || around[hit].is_empty() {
            continue;
        }
        // Breadth first from the hit piece, REACH pieces out.
        hops[hit] = 0;
        seen.push(hit);
        let mut next = 0;
        while next < seen.len() {
            let piece = seen[next];
            next += 1;
            if hops[piece] >= REACH {
                continue;
            }
            for &k in &around[piece] {
                let other = if bonds[k].a == piece {
                    bonds[k].b
                } else {
                    bonds[k].a
                };
                if hops[other] == u32::MAX {
                    hops[other] = hops[piece] + 1;
                    seen.push(other);
                }
            }
        }
        let share = force / around[hit].len() as f32;
        for (k, bond) in bonds.iter().enumerate().filter(|(k, _)| alive[*k]) {
            let hop = hops[bond.a].min(hops[bond.b]);
            if hop <= REACH {
                loads[k] += share * FALLOFF.powi(hop as i32);
            }
        }
        for piece in seen.drain(..) {
            hops[piece] = u32::MAX;
        }
    }
    loads
}

/// Moves every island but a body's first onto a body of its own.
fn split(world: &mut PhysicsWorld, slots: &mut [BodySlot], bonds: &[BondSlot], alive: &[bool]) {
    let roots = islands(slots.len(), bonds, alive);
    // Pieces in slot order: the first piece of each body keeps it.
    let mut keeper: Vec<(RigidBodyHandle, usize)> = Vec::new();
    let mut moving: Vec<(usize, Vec<usize>)> = Vec::new();
    for (i, slot) in slots.iter().enumerate() {
        let first = match keeper.iter().find(|(h, _)| *h == slot.handle) {
            Some(&(_, first)) => first,
            None => {
                keeper.push((slot.handle, i));
                i
            }
        };
        if roots[i] == roots[first] {
            continue;
        }
        match moving.iter_mut().find(|(root, _)| *root == roots[i]) {
            Some((_, members)) => members.push(i),
            None => moving.push((roots[i], vec![i])),
        }
    }
    if moving.is_empty() {
        return;
    }
    // Every body that loses pieces, as it moved before the split.
    let mut motions: Vec<(RigidBodyHandle, Motion)> = Vec::new();
    for (_, members) in &moving {
        let old = slots[members[0]].handle;
        if motions.iter().any(|(h, _)| *h == old) {
            continue;
        }
        if let Some(b) = world.bodies.get(old) {
            let motion = Motion {
                linear: b.linvel(),
                angular: b.angvel(),
                com: b.center_of_mass(),
            };
            motions.push((old, motion));
        }
    }
    let mut new_bodies = Vec::new();
    for (_, members) in &moving {
        let old = slots[members[0]].handle;
        let Some(&(_, motion)) = motions.iter().find(|(h, _)| *h == old) else {
            continue;
        };
        if let Some(new) = move_out(world, slots, members, motion) {
            new_bodies.push((new, motion));
        }
    }
    motions.extend(new_bodies);
    settle_velocities(world, &motions);
}

/// How a body moved and turned before a split.
#[derive(Clone, Copy)]
struct Motion {
    linear: Vector,
    angular: Vector,
    /// Its centre of mass, world space.
    com: Vector,
}

/// Puts `members` (pieces of one body) on a new body; returns it.
fn move_out(
    world: &mut PhysicsWorld,
    slots: &mut [BodySlot],
    members: &[usize],
    motion: Motion,
) -> Option<RigidBodyHandle> {
    let old = slots[members[0]].handle;
    let body = world.bodies.get(old)?;
    let reference = rapier_pose(slots[members[0]].local);
    let builder = RigidBodyBuilder::dynamic()
        .pose(*body.position() * reference)
        .user_data(u128::from(slots[members[0]].id.0))
        .can_sleep(body.activation().normalized_linear_threshold >= 0.0)
        .linvel(motion.linear)
        .angvel(motion.angular);
    let new = world.insert_body(builder);
    for &i in members {
        let old_local = rapier_pose(slots[i].local);
        let new_local = reference.inverse() * old_local;
        let handles = std::mem::take(&mut slots[i].colliders);
        for handle in handles {
            let Some(offset) = world
                .colliders
                .get(handle)
                .and_then(|c| c.position_wrt_parent().copied())
            else {
                continue;
            };
            let Some(mut collider) = world.remove_collider(handle) else {
                continue;
            };
            let at = new_local * (old_local.inverse() * offset);
            collider.set_position_wrt_parent(at);
            if collider.parent().is_none() {
                collider.set_position(at);
            }
            slots[i]
                .colliders
                .push(world.insert_collider(collider, Some(new)));
        }
        slots[i].handle = new;
        slots[i].local = our(new_local);
    }
    Some(new)
}

/// Recomputes the mass of every body a split touched and gives each the
/// velocity its new centre of mass had before (`motion` is the body the
/// pieces came from).
fn settle_velocities(world: &mut PhysicsWorld, bodies: &[(RigidBodyHandle, Motion)]) {
    let colliders = &world.colliders;
    for (handle, motion) in bodies {
        let Some(body) = world.bodies.get_mut(*handle) else {
            continue;
        };
        body.recompute_mass_properties_from_colliders(colliders);
        let arm = body.center_of_mass() - motion.com;
        body.set_linvel(motion.linear + motion.angular.cross(arm), true);
        body.set_angvel(motion.angular, true);
    }
}

fn our(pose: RPose) -> Pose {
    let q = pose.rotation;
    let t = pose.translation;
    Pose {
        position: [t.x, t.y, t.z],
        rotation: [q.x, q.y, q.z, q.w],
    }
}
