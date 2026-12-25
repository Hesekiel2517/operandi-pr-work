//! The Shallow Water kind of World item (physics_world_kinds.rs): its
//! settings and the box a new item starts with. The solver itself is
//! `operandi-physics` shallow_solver.rs; the item's box is its domain.
use glam::DVec3;
use serde_json::Value;

use crate::Result;

/// How wide and deep a new Shallow Water item's box is (metres); its
/// height leaves room for waves over the fill.
const START_SIZE: [f64; 3] = [2.0, 0.5, 2.0];

/// A new item's settings: the solver's own defaults.
pub(crate) fn defaults() -> Value {
    serde_json::to_value(operandi_physics::ShallowSettings::default())
        .expect("plain settings serialize")
}

/// A new item's mesh: a box standing on the ground plane, so the domain
/// can be moved and scaled like any mesh.
pub(crate) fn start_mesh() -> Result<crate::Mesh> {
    let [x, y, z] = START_SIZE;
    crate::primitives::primitive::cube_geometry(DVec3::new(0.0, y / 2.0, 0.0), DVec3::new(x, y, z))
}
