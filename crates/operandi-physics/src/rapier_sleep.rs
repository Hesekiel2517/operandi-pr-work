//! Bodies that start asleep, put to sleep in a way Rapier keeps.
//!
//! Rapier 0.36 loses the contacts of a body that goes into the world
//! asleep: its pair with the floor starts while the body is outside the
//! solver, starting it wakes the body, and the solver never takes the
//! pair up. The body then falls freely through what it rests on (a frame
//! of free fall, ~9 mm at 24 fps, is enough to drop a small body through
//! a thin floor for good). So every body goes in awake; one probe step,
//! too short to move anything, finds the contacts; every body gets its
//! pose and speed back; and only then do the start-asleep bodies fall
//! asleep. A setup with no start-asleep body skips all of it, so its run
//! stays exactly as it was.

use rapier3d::math::Vector;
use rapier3d::prelude::{PhysicsWorld, RigidBodyHandle};

/// How long the contact probe step lasts, s: enough for Rapier to find
/// and solve the contacts, far too short to move anything that matters
/// (a body at 10 m/s would go 10 µm, and its pose is put back anyway).
const PROBE_SECONDS: f32 = 1.0e-6;

/// Puts `sleepers` to sleep with their contacts in place. Call it once,
/// after every body, collider and joint is in the world and before the
/// first step.
pub(crate) fn start_asleep(world: &mut PhysicsWorld, sleepers: &[RigidBodyHandle]) {
    if sleepers.is_empty() {
        return;
    }
    let saved: Vec<_> = (world.bodies.iter())
        .filter(|(handle, body)| !body.is_fixed() && !sleepers.contains(handle))
        .map(|(handle, body)| (handle, *body.position(), body.linvel(), body.angvel()))
        .collect();
    let (dt, gravity) = (world.integration_parameters.dt, world.gravity);
    world.integration_parameters.dt = PROBE_SECONDS;
    world.gravity = Vector::ZERO;
    world.step();
    world.integration_parameters.dt = dt;
    world.gravity = gravity;
    for (handle, pose, linear, angular) in saved {
        if let Some(body) = world.bodies.get_mut(handle) {
            body.set_position(pose, false);
            body.set_linvel(linear, false);
            body.set_angvel(angular, false);
        }
    }
    for &handle in sleepers {
        if let Some(body) = world.bodies.get_mut(handle) {
            body.sleep();
        }
    }
}
