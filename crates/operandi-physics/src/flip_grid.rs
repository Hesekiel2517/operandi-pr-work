//! The FLIP liquid's grid transfers (stage 10): particles to the MAC grid
//! and back, which voxels hold liquid, and carrying the velocity out into
//! the air.
//!
//! Particle to grid: each particle spreads its velocity component onto the
//! eight nearest faces across that axis with trilinear weights (the "tent"
//! kernel of Zhu and Bridson 2005); a face's velocity is the weighted
//! mean, and a face no particle reached has none. Grid to particle samples
//! the faces back trilinearly. Velocities past the liquid are filled in
//! layer by layer from known neighbouring faces (Bridson, "Fluid
//! Simulation for Computer Graphics", velocity extrapolation), so a
//! particle near the surface and the advection's trace read sensible
//! values.
//!
//! The particle-to-grid sum runs on one thread in particle order; the
//! per-particle parts (sampling, advection) go through `par_map`, whose
//! result doesn't depend on the thread count. Same input, same bits.

use crate::smoke_advect::{Dims, Field, sample};
use crate::smoke_pressure::for_each_face;

/// The face velocities across x, y and z.
pub(crate) type Faces = [Vec<f32>; 3];

/// Face velocities and which faces have one.
pub(crate) struct Transfer {
    pub vel: Faces,
    pub known: [Vec<bool>; 3],
}

/// One of the eight faces around a point, as [`corners`] visits them.
pub(crate) struct Corner {
    /// The face's index in its axis's face grid.
    pub face: usize,
    /// Its trilinear weight.
    pub weight: f32,
    /// The face's position minus the point's, in voxels.
    pub delta: [f32; 3],
    /// How the weight changes as the point moves, per voxel.
    pub gradient: [f32; 3],
}

/// The faces across `axis` around `g` (voxels from the grid's corner) with
/// their trilinear weights; corners outside the grid are skipped.
pub(crate) fn corners(d: &Dims, axis: usize, g: [f32; 3], mut visit: impl FnMut(&Corner)) {
    let size = d.face_size(axis);
    let offset = Dims::node_offset(Some(axis));
    let mut base = [0i64; 3];
    let mut frac = [0f32; 3];
    for a in 0..3 {
        let x = g[a] - offset[a];
        let f = x.floor();
        base[a] = f as i64;
        frac[a] = x - f;
    }
    for corner in 0..8 {
        let up = [0, 1, 2].map(|a| (corner >> a) & 1 == 1);
        let mut weight = 1.0;
        let mut face = 0usize;
        let mut stride = 1usize;
        let mut inside = true;
        for a in 0..3 {
            let at = base[a] + i64::from(up[a]);
            if at < 0 || at >= size[a] as i64 {
                inside = false;
                break;
            }
            weight *= if up[a] { frac[a] } else { 1.0 - frac[a] };
            face += at as usize * stride;
            stride *= size[a];
        }
        if !inside {
            continue;
        }
        let factor = |b: usize| if up[b] { frac[b] } else { 1.0 - frac[b] };
        let gradient = [0, 1, 2].map(|a| {
            let sign = if up[a] { 1.0 } else { -1.0 };
            (0..3).filter(|&b| b != a).fold(sign, |g, b| g * factor(b))
        });
        let delta = [0, 1, 2].map(|a| f32::from(u8::from(up[a])) - frac[a]);
        visit(&Corner {
            face,
            weight,
            delta,
            gradient,
        });
    }
}

/// Where a world point is, in voxels from the grid's corner.
pub(crate) fn grid_point(d: &Dims, p: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|a| (p[a] - d.origin[a]) / d.dx)
}

/// Particle to grid: each face's weighted mean velocity.
pub(crate) fn to_grid(d: &Dims, positions: &[[f32; 3]], velocities: &[[f32; 3]]) -> Transfer {
    spread(d, positions, |i, axis, _| velocities[i][axis])
}

/// Particle to grid with each particle's own value per face: `value(i,
/// axis, corner)` is what particle `i` gives the face across `axis` at
/// `corner`. A face's velocity is the weighted mean of what it got.
pub(crate) fn spread(
    d: &Dims,
    positions: &[[f32; 3]],
    value: impl Fn(usize, usize, &Corner) -> f32,
) -> Transfer {
    let mut vel: Faces = [0, 1, 2].map(|a| vec![0.0f32; d.face_size(a).iter().product()]);
    let mut weight: Faces = vel.clone();
    for (i, p) in positions.iter().enumerate() {
        let g = grid_point(d, *p);
        for axis in 0..3 {
            let (vel, weight) = (&mut vel[axis], &mut weight[axis]);
            corners(d, axis, g, |c| {
                if c.weight > 0.0 {
                    vel[c.face] += c.weight * value(i, axis, c);
                    weight[c.face] += c.weight;
                }
            });
        }
    }
    let known = [0, 1, 2].map(|a| {
        vel[a]
            .iter_mut()
            .zip(&weight[a])
            .map(|(v, &w)| {
                if w > 0.0 {
                    *v /= w;
                    true
                } else {
                    false
                }
            })
            .collect()
    });
    Transfer { vel, known }
}

/// The voxel a point is in, clamped to the grid.
pub(crate) fn cell_of(d: &Dims, p: [f32; 3]) -> usize {
    let g = grid_point(d, p);
    let ijk = [0, 1, 2].map(|a| (g[a].floor().max(0.0) as usize).min(d.n[a] - 1));
    d.cell(ijk[0], ijk[1], ijk[2])
}

/// Voxels with a particle in them that aren't solid.
pub(crate) fn liquid_cells(d: &Dims, positions: &[[f32; 3]], solid: &[bool]) -> Vec<bool> {
    let mut liquid = vec![false; d.cells()];
    for p in positions {
        let c = cell_of(d, *p);
        liquid[c] = !solid[c];
    }
    liquid
}

/// The faces with a liquid voxel on either side.
pub(crate) fn liquid_faces(d: &Dims, liquid: &[bool]) -> [Vec<bool>; 3] {
    [0, 1, 2].map(|axis| {
        let mut known = vec![false; d.face_size(axis).iter().product()];
        for_each_face(d, axis, |face, lower, upper| {
            known[face] = [lower, upper].into_iter().flatten().any(|c| liquid[c]);
        });
        known
    })
}

/// Fills unknown faces from their known neighbours (along the same axis's
/// face grid), one layer at a time, `layers` deep; faces left unknown are
/// zero. Each layer only visits the faces next to the one before, and
/// takes its values from known faces only, so the order of the visits
/// doesn't change the result.
pub(crate) fn extrapolate(d: &Dims, vel: &mut Faces, known: &mut [Vec<bool>; 3], layers: u32) {
    for axis in 0..3 {
        let size = d.face_size(axis);
        let (field, known) = (&mut vel[axis], &mut known[axis]);
        let mut front = Vec::new();
        for (face, (v, &k)) in field.iter_mut().zip(known.iter()).enumerate() {
            if k {
                front.push(face);
            } else {
                *v = 0.0;
            }
        }
        let mut queued = vec![false; field.len()];
        for _ in 0..layers {
            let mut next = Vec::new();
            for &face in &front {
                neighbours(size, face, |m| {
                    if !known[m] && !queued[m] {
                        queued[m] = true;
                        next.push(m);
                    }
                });
            }
            if next.is_empty() {
                break;
            }
            next.sort_unstable();
            let values: Vec<f32> = next
                .iter()
                .map(|&face| {
                    let (mut sum, mut count) = (0.0f32, 0u32);
                    neighbours(size, face, |m| {
                        if known[m] {
                            sum += field[m];
                            count += 1;
                        }
                    });
                    sum / count.max(1) as f32
                })
                .collect();
            for (&face, value) in next.iter().zip(values) {
                field[face] = value;
                known[face] = true;
            }
            front = next;
        }
    }
}

/// Calls `visit` for the up to six neighbours of node `index` in a grid of
/// `size` nodes, in a fixed order.
fn neighbours(size: [usize; 3], index: usize, mut visit: impl FnMut(usize)) {
    let stride = [1, size[0], size[0] * size[1]];
    let ijk = [
        index % size[0],
        (index / size[0]) % size[1],
        index / (size[0] * size[1]),
    ];
    for a in 0..3 {
        if ijk[a] > 0 {
            visit(index - stride[a]);
        }
        if ijk[a] + 1 < size[a] {
            visit(index + stride[a]);
        }
    }
}

/// The grid's velocity at `g` (voxels from the corner), m/s.
pub(crate) fn velocity_at(d: &Dims, vel: &Faces, g: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|a| {
        let field = Field {
            data: &vel[a],
            size: d.face_size(a),
            offset: Dims::node_offset(Some(a)),
        };
        sample(&field, g)
    })
}

/// The velocity at each voxel's centre: the mean of its two faces per axis.
pub(crate) fn centre_velocities(d: &Dims, vel: &Faces) -> Vec<[f32; 3]> {
    let n = d.n;
    let mut out = vec![[0.0f32; 3]; d.cells()];
    for k in 0..n[2] {
        for j in 0..n[1] {
            for i in 0..n[0] {
                let c = d.cell(i, j, k);
                let u = i + (n[0] + 1) * (j + n[1] * k);
                let v = i + n[0] * (j + (n[1] + 1) * k);
                out[c] = [
                    0.5 * (vel[0][u] + vel[0][u + 1]),
                    0.5 * (vel[1][v] + vel[1][v + n[0]]),
                    0.5 * (vel[2][c] + vel[2][c + n[0] * n[1]]),
                ];
            }
        }
    }
    out
}
