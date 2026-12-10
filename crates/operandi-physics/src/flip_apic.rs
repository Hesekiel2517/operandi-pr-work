//! APIC transfers for the FLIP liquid (Jiang, Schroeder, Selle, Teran and
//! Stomakhin 2015, "The Affine Particle-In-Cell Method"), on the MAC grid.
//!
//! Each particle carries, besides its velocity, the velocity's gradient
//! `C` (a 3 × 3 matrix, 1/s). Particle to grid, a face gets the particle's
//! velocity component plus `C`'s row for that component times the step
//! from the particle to the face; grid to particle, the particle takes the
//! grid's velocity (as PIC) and the gradient of the grid's trilinear
//! interpolation at its position as its new `C`. For trilinear weights that
//! gradient is the APIC matrix `B D⁻¹` of the paper, so linear motion
//! (translation, rotation, shear) goes to the grid and back unchanged:
//! no PIC damping, and none of FLIP's noise.
//!
//! The sums run in particle order on one thread, as for FLIP: the same
//! input gives the same bits.

use crate::flip_grid::{Faces, Transfer, corners, spread};
use crate::smoke_advect::Dims;

/// How far inside its outermost faces, in voxels, a clamped sample sits,
/// so all eight of its faces are on the grid.
const EDGE: f32 = 1.0e-4;

/// A particle's velocity gradient, row-major (`3 * a + b` is d v_a / d x_b).
pub(crate) type Affine = [f32; 9];

/// Particle to grid with each particle's affine velocity.
pub(crate) fn to_grid_affine(
    d: &Dims,
    positions: &[[f32; 3]],
    velocities: &[[f32; 3]],
    affine: &[Affine],
) -> Transfer {
    spread(d, positions, |i, axis, corner| {
        let c = &affine[i];
        let step = (0..3).fold(0.0, |s, b| s + c[3 * axis + b] * corner.delta[b]);
        velocities[i][axis] + step * d.dx
    })
}

/// The gradient of the grid's velocity at `g` (voxels from the grid's
/// corner), 1/s: what a particle there carries as its new [`Affine`]. Like
/// [`crate::flip_grid::velocity_at`], a point past a field's outermost
/// faces reads the outermost value, so along such an axis the gradient is
/// zero.
pub(crate) fn affine_at(d: &Dims, vel: &Faces, g: [f32; 3]) -> Affine {
    let mut out = [0.0f32; 9];
    for (axis, field) in vel.iter().enumerate() {
        let size = d.face_size(axis);
        let offset = Dims::node_offset(Some(axis));
        let mut inside = [true; 3];
        let at = [0, 1, 2].map(|b| {
            let top = (size[b] - 1) as f32;
            let x = g[b] - offset[b];
            inside[b] = top > 0.0 && (0.0..top).contains(&x);
            x.clamp(0.0, (top - EDGE).max(0.0)) + offset[b]
        });
        corners(d, axis, at, |c| {
            let u = field[c.face];
            for b in 0..3 {
                if inside[b] {
                    out[3 * axis + b] += c.gradient[b] * u;
                }
            }
        });
    }
    out.map(|x| x / d.dx)
}
