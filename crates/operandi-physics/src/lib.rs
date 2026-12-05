//! Operandi's physics (stage 0: rigid bodies on Rapier).
//!
//! This crate knows nothing of Operandi's scene. Core turns the scene into
//! a plain-data [`SimSetup`], hands it over, and turns the answers
//! ([`FrameState`], [`DebugDraw`], [`CacheStatus`]) back into poses and
//! overlays. See README.md for the calls and the stage plan.
//!
//! All names are provisional until the Dynamics behaviour spec lands.

mod error;
mod results;
mod setup;

pub use error::{PhysicsError, Result};
pub use results::{
    BodyState, CacheStatus, Contact, DebugArrow, DebugDraw, DebugDrawOptions, DebugKind, DebugLine,
    DebugPoint, FrameState, FrameStatus, Outcome, Progress,
};
pub use setup::{
    BodyDesc, BodyId, BodyKind, ColliderDesc, ColliderShape, CollisionGroup, FrameRate,
    IDENTITY_QUAT, KinematicTrack, MassSpec, Pose, Quat, SimSetup, SolverSettings, Vec3, Velocity,
};

#[cfg(test)]
mod setup_tests;
#[cfg(test)]
mod test_scenes;
