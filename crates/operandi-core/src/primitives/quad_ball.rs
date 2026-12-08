//! The Sphere's Quad Ball mode (spec rounded-cube-quad-ball-2026-12-02,
//! QB-01/QB-02 v2; measured cases PRIM-S-02 and PRIM-B3-01): a cube whose
//! faces are split evenly into (Level + 1) × (Level + 1) quads, every
//! point pushed straight out onto one sphere. Meant as a cage to
//! subdivide, so it's bigger than the nominal radius.
use crate::{Mesh, Result};
use glam::DVec3;

/// Level 0's corners sit at this many radii along each axis (measured at
/// Size 0.5, 1 and 2: 0.654591 / 0.5).
const LEVEL_ZERO_HALF_SIDE: f64 = 1.309182;
/// Levels 1 to 6: every point sits this many radii from the centre
/// (measured, QB-01 v2; the formula behind it isn't known).
const SPLIT_RADIUS: [f64; 6] = [1.24533, 1.14025, 1.08108, 1.05485, 1.03842, 1.02881];
/// Highest Level (the table's last row; 294 quads).
pub const MAX_LEVEL: u32 = SPLIT_RADIUS.len() as u32;

/// The Quad Ball centred on `position` with semiaxes `radius`, split
/// `level` times. Unequal radii scale each axis on its own (QB-02).
/// UVs use the Cube's layout, one tile per cube face.
pub(crate) fn quad_ball(
    position: DVec3,
    radius: DVec3,
    level: u32,
    make_uvs: bool,
) -> Result<Mesh> {
    if level > MAX_LEVEL {
        return Err(format!("Quad Ball Level goes up to {MAX_LEVEL}"));
    }
    if !radius.is_finite() || radius.min_element() <= 0. {
        return Err("Quad Ball needs a positive radius on every axis".into());
    }
    let split = level + 1;
    // A cube from -1 to 1 on every axis, split evenly, with the Cube's UVs
    // laid out while its faces are still flat.
    let mut mesh = crate::segmented_cube(DVec3::ZERO, DVec3::splat(2.), [split; 3])?;
    if make_uvs {
        crate::add_cube_uvs(&mut mesh, DVec3::ZERO, DVec3::splat(2.))?;
    }
    let distance = match level.checked_sub(1) {
        None => LEVEL_ZERO_HALF_SIDE * 3f64.sqrt(),
        Some(row) => SPLIT_RADIUS[row as usize],
    };
    for p in &mut mesh.vertices {
        *p = position + p.normalize() * distance * radius;
    }
    mesh.validate()?;
    Ok(mesh)
}
