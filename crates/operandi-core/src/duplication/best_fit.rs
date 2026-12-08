//! Best-fit placement of one mesh onto a congruent copy (Convert to
//! Instancer): the rigid transform (optionally with one uniform scale)
//! that carries the source's points onto the target's, even when the
//! copy's placement is baked into its vertices.
//!
//! Ported from the h3d_propagate_tools Modo kit, version 2.1
//! (`scripts/fit_utils.py`, `scripts/mesh_fit.py`), moved from Python to
//! Rust and glam. Nothing of the kit's Modo glue is used.
//!
//! Copyright (c) 2025-2026 Dmytro Holub; Copyright (c) 2026 Leonard
//! Billeke (the kit's 2026 update, these two files). Licensed under the
//! MIT licence (confirmed by Dmytro Holub, 2026-11-30); the full text is
//! in `LICENSES/MIT-h3d_propagate_tools.txt`.
//!
//! Method: Kabsch / Horn least squares. The rotation comes from the
//! cross-covariance H of the centred point sets, H = U S Vᵀ, R = V Uᵀ,
//! with V and S from a Jacobi eigen-decomposition of HᵀH; a negative
//! determinant means a mirror (refused) unless the points are planar or
//! collinear, where the free axis' sign is only a handedness choice.
use glam::{DMat3, DMat4, DVec3};

/// Most corresponding points one fit reads; larger meshes are sampled
/// evenly (the kit's `SAMPLE_CAP`).
pub const SAMPLE_CAP: usize = 2000;
/// Largest fit error, relative to the target's largest extent, that still
/// counts as the same shape (the kit's default tolerance).
pub const TOLERANCE: f64 = 1e-3;

/// One fit's result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// Carries a source point onto its target point.
    pub matrix: DMat4,
    /// Root mean square distance left after the fit.
    pub rms: f64,
    /// The targets' largest axis extent.
    pub size: f64,
    /// The uniform scale (1 without `allow_scale`).
    pub scale: f64,
    /// The best fit is a mirror image.
    pub reflected: bool,
}

impl Fit {
    /// The error relative to the target's size.
    pub fn relative_error(&self) -> f64 {
        if self.size < 1e-12 {
            self.rms
        } else {
            self.rms / self.size
        }
    }
}

/// Indices of at most `cap` points spread evenly over `count`.
pub fn sample(count: usize, cap: usize) -> Vec<usize> {
    if count <= cap {
        return (0..count).collect();
    }
    (0..cap).map(|i| i * count / cap).collect()
}

/// Eigenvalues and eigenvectors (columns) of the symmetric `a`.
fn jacobi_eigen(a: DMat3) -> ([f64; 3], [DVec3; 3]) {
    let mut m = a.to_cols_array_2d(); // m[col][row]; symmetric anyway
    let mut v = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];
    for _ in 0..50 {
        let off = m[0][1].powi(2) + m[0][2].powi(2) + m[1][2].powi(2);
        if off < 1e-20 {
            break;
        }
        for (p, q) in [(0usize, 1usize), (0, 2), (1, 2)] {
            if m[p][q].abs() < 1e-300 {
                continue;
            }
            let theta = (m[q][q] - m[p][p]) / (2. * m[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.).sqrt());
            let t = if theta == 0. { 1. } else { t };
            let c = 1. / (t * t + 1.).sqrt();
            let s = t * c;
            for row in &mut m {
                let (mkp, mkq) = (row[p], row[q]);
                row[p] = c * mkp - s * mkq;
                row[q] = s * mkp + c * mkq;
            }
            let (mp, mq) = (m[p], m[q]);
            for k in 0..3 {
                m[p][k] = c * mp[k] - s * mq[k];
                m[q][k] = s * mp[k] + c * mq[k];
            }
            for row in &mut v {
                let (vp, vq) = (row[p], row[q]);
                row[p] = c * vp - s * vq;
                row[q] = s * vp + c * vq;
            }
        }
    }
    let col = |k: usize| DVec3::new(v[0][k], v[1][k], v[2][k]);
    ([m[0][0], m[1][1], m[2][2]], [col(0), col(1), col(2)])
}

/// Two unit vectors perpendicular to `u` and each other.
fn perpendiculars(u: DVec3) -> (DVec3, DVec3) {
    let seed = if u.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
    let a = u.cross(seed).normalize();
    (a, u.cross(a).normalize())
}

/// The transform that carries `src` onto `dst` (corresponding points) as
/// closely as least squares allows. `None` for empty or unequal input.
pub fn best_fit(src: &[DVec3], dst: &[DVec3], allow_scale: bool) -> Option<Fit> {
    let n = src.len();
    if n == 0 || dst.len() != n {
        return None;
    }
    let mean = |p: &[DVec3]| p.iter().copied().sum::<DVec3>() / n as f64;
    let (sc, dc) = (mean(src), mean(dst));
    // H = Σ p qᵀ (columns: H * e_b = Σ p * q_b).
    let mut h = DMat3::ZERO;
    for (s, d) in src.iter().zip(dst) {
        let (p, q) = (*s - sc, *d - dc);
        h += DMat3::from_cols(p * q.x, p * q.y, p * q.z);
    }
    let (values, vectors) = jacobi_eigen(h.transpose() * h);
    let mut order = [0usize, 1, 2];
    order.sort_by(|a, b| values[*b].total_cmp(&values[*a]));
    let v: [DVec3; 3] = order.map(|i| vectors[i]);
    let sigma: [f64; 3] = order.map(|i| values[i].max(0.).sqrt());
    let top = sigma[0].max(1e-12);
    let mut u: [Option<DVec3>; 3] =
        [0, 1, 2].map(|k| (sigma[k] > 1e-9 * top).then(|| (h * v[k]) / sigma[k]));
    // Planar or collinear points leave directions free: complete them.
    match u.iter().flatten().count() {
        2 => {
            let fill = u[0].unwrap().cross(u[1].unwrap()).normalize();
            u[2] = Some(fill);
        }
        1 => {
            let (a, b) = perpendiculars(u[0].unwrap());
            u[1] = Some(a);
            u[2] = Some(b);
        }
        0 => u = [Some(DVec3::X), Some(DVec3::Y), Some(DVec3::Z)],
        _ => {}
    }
    let mut u = u.map(|c| c.unwrap_or(DVec3::Z));
    // With H = Σ p qᵀ = U S Vᵀ (u_k = H v_k / σ_k), q ≈ R p for R = V Uᵀ.
    let rotation = |u: &[DVec3; 3]| {
        DMat3::from_cols(v[0], v[1], v[2]) * DMat3::from_cols(u[0], u[1], u[2]).transpose()
    };
    let mut r = rotation(&u);
    let degenerate = sigma[2] <= 1e-6 * top;
    let mut reflected = false;
    if r.determinant() < 0. {
        u[2] = -u[2];
        r = rotation(&u);
        reflected = !degenerate;
    }
    let scale = if allow_scale {
        let (mut num, mut den) = (0., 0.);
        for (s, d) in src.iter().zip(dst) {
            let (p, q) = (*s - sc, *d - dc);
            num += q.dot(r * p);
            den += p.length_squared();
        }
        if den > 1e-20 { num / den } else { 1. }
    } else {
        1.
    };
    let linear = r * scale;
    let matrix = DMat4::from_mat3(linear) * DMat4::from_translation(-sc);
    let matrix = DMat4::from_translation(dc) * matrix;
    let err: f64 = src
        .iter()
        .zip(dst)
        .map(|(s, d)| matrix.transform_point3(*s).distance_squared(*d))
        .sum();
    let (lo, hi) = dst.iter().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    );
    Some(Fit {
        matrix,
        rms: (err / n as f64).sqrt(),
        size: (hi - lo).max_element(),
        scale,
        reflected,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DQuat;

    fn shape() -> Vec<DVec3> {
        vec![
            DVec3::new(0., 0., 0.),
            DVec3::new(1., 0., 0.),
            DVec3::new(0., 2., 0.),
            DVec3::new(0., 0., 3.),
            DVec3::new(1., 1., 0.5),
            DVec3::new(-0.5, 0.3, 1.2),
        ]
    }

    #[test]
    fn a_turned_moved_copy_fits_exactly() {
        let m = DMat4::from_scale_rotation_translation(
            DVec3::ONE,
            DQuat::from_euler(glam::EulerRot::XYZ, 0.3, -1.1, 2.0),
            DVec3::new(5., -2., 1.),
        );
        let dst: Vec<DVec3> = shape().iter().map(|p| m.transform_point3(*p)).collect();
        let fit = best_fit(&shape(), &dst, false).unwrap();
        assert!(fit.matrix.abs_diff_eq(m, 1e-9), "{:?}", fit.matrix);
        assert!(fit.relative_error() < 1e-9 && !fit.reflected);
    }

    #[test]
    fn uniform_scale_fits_only_when_allowed() {
        let m = DMat4::from_scale_rotation_translation(
            DVec3::splat(2.5),
            DQuat::from_rotation_y(0.7),
            DVec3::new(1., 2., 3.),
        );
        let dst: Vec<DVec3> = shape().iter().map(|p| m.transform_point3(*p)).collect();
        let fit = best_fit(&shape(), &dst, true).unwrap();
        assert!(fit.matrix.abs_diff_eq(m, 1e-9));
        assert!((fit.scale - 2.5).abs() < 1e-9);
        assert!(best_fit(&shape(), &dst, false).unwrap().relative_error() > TOLERANCE);
    }

    #[test]
    fn a_mirror_image_is_reported() {
        let dst: Vec<DVec3> = shape().iter().map(|p| DVec3::new(-p.x, p.y, p.z)).collect();
        assert!(best_fit(&shape(), &dst, false).unwrap().reflected);
    }

    #[test]
    fn a_flat_shape_turned_over_is_no_mirror() {
        let flat: Vec<DVec3> = [(0., 0.), (2., 0.), (0., 1.), (2., 1.), (0.5, 0.2)]
            .iter()
            .map(|(x, y)| DVec3::new(*x, *y, 0.))
            .collect();
        let m = DMat4::from_rotation_x(std::f64::consts::PI) * DMat4::from_translation(DVec3::Z);
        let dst: Vec<DVec3> = flat.iter().map(|p| m.transform_point3(*p)).collect();
        let fit = best_fit(&flat, &dst, false).unwrap();
        assert!(!fit.reflected);
        assert!(fit.relative_error() < 1e-9);
    }

    #[test]
    fn a_different_shape_misses_the_tolerance() {
        let mut dst = shape();
        dst[3] = DVec3::new(0., 0., 4.);
        assert!(best_fit(&shape(), &dst, false).unwrap().relative_error() > TOLERANCE);
    }

    #[test]
    fn sampling_spreads_evenly() {
        assert_eq!(sample(5, 10), vec![0, 1, 2, 3, 4]);
        let s = sample(10_000, 2000);
        assert_eq!(s.len(), 2000);
        assert_eq!(s[1], 5);
    }
}
