//! Deforming a splat cloud through a proxy mesh. The proxy has one point
//! per splat of a (possibly subsampled) driver set; any deformer can move
//! it. Each splat is bound once to its `k` nearest driver rest points with
//! inverse-distance weights, then follows their displacement, and turns
//! with the local deformation gradient (its closest rotation, by polar
//! decomposition) so ellipses rotate with the surface instead of smearing.
//!
//! Adapted from GSplatKit `source/gs_deform.hpp` at commit
//! eb5d12515a50067992cf1cb1480c8ed66c177210 (github.com/Hesekiel2517/GSplatKit).
//!
//! Copyright (c) 2026 Leonard Billeke. Licensed under the MIT licence; the
//! full text is in `LICENSES/MIT-GSplatKit.txt`.

use crate::splat_filter::{HashGrid, insert_nearest};
use glam::{DMat3, DVec3, Quat, Vec3};

/// Each target's `k` drivers and their normalised weights.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Binding {
    pub k: usize,
    pub drivers: Vec<u32>,
    pub weights: Vec<f32>,
}

/// Binds every target to its `k` nearest `rest` points. `cell` is the
/// hash grid's cell size (about the drivers' spacing).
pub fn bind(rest: &[Vec3], targets: &[Vec3], k: usize, cell: f32) -> Binding {
    let k = k.max(1);
    let cell = if cell > 0.0 { cell } else { 1.0 };
    let inv = 1.0 / cell;
    let grid = HashGrid::build(rest.iter().map(|p| (*p * inv).floor()), rest.len());
    let mut drivers = vec![0u32; targets.len() * k];
    let mut weights = vec![0f32; targets.len() * k];
    let mut best_d = vec![f32::MAX; k];
    let mut best_i = vec![0u32; k];
    for (t, p) in targets.iter().enumerate() {
        let c = (*p * inv).floor();
        // Widen the ring until k drivers are found (driver sets can be sparse).
        for ring in 1..=4i32 {
            best_d.fill(f32::MAX);
            best_i.fill(0);
            for dx in -ring..=ring {
                for dy in -ring..=ring {
                    for dz in -ring..=ring {
                        let cell = c + Vec3::new(dx as f32, dy as f32, dz as f32);
                        for &j in grid.bucket(cell) {
                            let d2 = rest[j as usize].distance_squared(*p);
                            if let Some(slot) = insert_nearest(&mut best_d, d2) {
                                best_i[slot..].rotate_right(1);
                                best_i[slot] = j;
                            }
                        }
                    }
                }
            }
            if best_d.iter().all(|d| *d < f32::MAX) {
                break;
            }
        }
        let row = t * k..(t + 1) * k;
        let w: Vec<f32> = best_d
            .iter()
            .map(|d| {
                if *d < f32::MAX {
                    1.0 / (d + 1e-12)
                } else {
                    0.0
                }
            })
            .collect();
        let sum: f32 = w.iter().sum();
        for (slot, (weight, driver)) in weights[row.clone()]
            .iter_mut()
            .zip(&mut drivers[row])
            .enumerate()
        {
            *weight = if sum > 0.0 { w[slot] / sum } else { 0.0 };
            *driver = best_i[slot];
        }
    }
    Binding {
        k,
        drivers,
        weights,
    }
}

/// Moves the targets by the drivers' displacement from `rest` to
/// `deformed`. With `rotations`, also gives each target's local rotation.
pub fn apply(
    binding: &Binding,
    rest: &[Vec3],
    deformed: &[Vec3],
    targets: &[Vec3],
    mut rotations: Option<&mut Vec<Quat>>,
) -> Vec<Vec3> {
    let k = binding.k;
    if let Some(r) = rotations.as_deref_mut() {
        r.clear();
        r.reserve(targets.len());
    }
    targets
        .iter()
        .enumerate()
        .map(|(t, p)| {
            let row = || {
                (t * k..(t + 1) * k)
                    .map(|i| (binding.drivers[i] as usize, binding.weights[i]))
                    .filter(|(_, w)| *w > 0.0)
            };
            let mut displacement = Vec3::ZERO;
            let (mut rest_centre, mut deformed_centre) = (DVec3::ZERO, DVec3::ZERO);
            for (j, w) in row() {
                displacement += w * (deformed[j] - rest[j]);
                rest_centre += w as f64 * rest[j].as_dvec3();
                deformed_centre += w as f64 * deformed[j].as_dvec3();
            }
            if let Some(out) = rotations.as_deref_mut() {
                // Local deformation gradient A = (Σ w dd drᵀ)(Σ w dr drᵀ)⁻¹.
                let (mut s_dd, mut s_dr) = (DMat3::ZERO, DMat3::ZERO);
                for (j, w) in row() {
                    let dr = rest[j].as_dvec3() - rest_centre;
                    let dd = deformed[j].as_dvec3() - deformed_centre;
                    s_dd += outer(dd, dr) * w as f64;
                    s_dr += outer(dr, dr) * w as f64;
                }
                // Tested relative to its size: a splat that sits on a
                // driver weights that driver by ~1e12, so the others'
                // spread is tiny in absolute terms but still well shaped.
                // (GSplatKit's absolute test left such splats unturned.)
                let size = s_dr.x_axis.x + s_dr.y_axis.y + s_dr.z_axis.z;
                let rotation = if size.is_nan()
                    || size <= 0.0
                    || s_dr.determinant() < 1e-9 * (size / 3.0).powi(3)
                {
                    DMat3::IDENTITY
                } else {
                    polar_rotation(s_dd * s_dr.inverse())
                };
                out.push(Quat::from_mat3(&rotation.as_mat3()).normalize());
            }
            *p + displacement
        })
        .collect()
}

fn outer(a: DVec3, b: DVec3) -> DMat3 {
    DMat3::from_cols(a * b.x, a * b.y, a * b.z)
}

/// The rotation closest to `a`, by iterating R ← ½ (R + R⁻ᵀ).
pub fn polar_rotation(a: DMat3) -> DMat3 {
    let mut r = a;
    for _ in 0..12 {
        if r.determinant().abs() < 1e-18 {
            break;
        }
        let next = 0.5 * (r + r.inverse().transpose());
        let diff: f64 = (next - r).to_cols_array().iter().map(|v| v.abs()).sum();
        r = next;
        if diff < 1e-12 {
            break;
        }
    }
    r
}
