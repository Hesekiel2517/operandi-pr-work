//! Frames along a cable path (Cable Geometry, Cable Sim).
//!
//! Ported from qkCableKit `libs/qkcable/geo/frames.py` (MIT, Copyright (c)
//! 2026 Leonard Billeke; notice in `docs/licenses/qkcablekit/LICENSE`).
//!
//! Rotation minimizing frames by double reflection after Wang, Jüttler,
//! Zheng and Liu, "Computation of Rotation Minimizing Frames", ACM TOG
//! 27(1), 2008, table I: global error O(h⁴), no threshold for almost
//! straight pieces, the same frames forward and backward.
//!
//! Convention: points `x`, unit tangents `t`, normals `r` with r·t = 0;
//! the binormal is t × r.
use glam::DVec3;

/// Degrees: an Up vector closer than this to the tangent is useless.
pub const UP_MIN_ANGLE: f64 = 5.0;

pub(crate) fn unit(v: DVec3) -> DVec3 {
    v / v.length().max(1e-300)
}

/// Even point spacing within `tol` (the normal case behind Cable Sim).
pub fn is_uniform(x: &[DVec3], tol: f64) -> bool {
    if x.len() < 2 {
        return false;
    }
    let h: Vec<f64> = x.windows(2).map(|w| (w[1] - w[0]).length()).collect();
    let lo = h.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = h.iter().copied().fold(0., f64::max);
    lo > 0. && hi <= (1. + tol) * lo
}

/// Unit tangents per point. Even spacing and at least five points: the
/// five-point formula inside and one-sided five-point differences of the
/// same order at the ends; otherwise the central difference weighted by
/// segment lengths.
pub fn tangents(x: &[DVec3]) -> Vec<DVec3> {
    let n = x.len();
    if n < 2 {
        return vec![DVec3::Z; n];
    }
    if n >= 5 && is_uniform(x, 0.01) {
        let mut t = vec![DVec3::ZERO; n];
        for i in 2..n - 2 {
            t[i] = x[i - 2] - 8. * x[i - 1] + 8. * x[i + 1] - x[i + 2];
        }
        t[0] = -25. * x[0] + 48. * x[1] - 36. * x[2] + 16. * x[3] - 3. * x[4];
        t[1] = -3. * x[0] - 10. * x[1] + 18. * x[2] - 6. * x[3] + x[4];
        t[n - 1] =
            25. * x[n - 1] - 48. * x[n - 2] + 36. * x[n - 3] - 16. * x[n - 4] + 3. * x[n - 5];
        t[n - 2] = 3. * x[n - 1] + 10. * x[n - 2] - 18. * x[n - 3] + 6. * x[n - 4] - x[n - 5];
        return t.into_iter().map(unit).collect();
    }
    let h: Vec<f64> = x.windows(2).map(|w| (w[1] - w[0]).length()).collect();
    let u: Vec<DVec3> = x
        .windows(2)
        .zip(&h)
        .map(|(w, &h)| (w[1] - w[0]) / h.max(1e-300))
        .collect();
    let mut t = vec![DVec3::ZERO; n];
    t[0] = u[0];
    t[n - 1] = u[n - 2];
    for i in 1..n - 1 {
        let (hp, hn) = (h[i - 1], h[i]);
        t[i] = (hn * u[i - 1] + hp * u[i]) / (hp + hn).max(1e-300);
    }
    t.into_iter().map(unit).collect()
}

/// The start normal from the Up vector, in the normal plane of `t0`. An Up
/// within 5° of `t0` falls back to the world axis with the smallest part in
/// `t0`. Returns (normal, fell back): falling back means the frame may jump
/// over time there.
pub fn start_normal(t0: DVec3, up: DVec3) -> (DVec3, bool) {
    let t0 = unit(t0);
    let fallback = if up.length() < 1e-12 {
        true
    } else {
        unit(up).dot(t0).abs() > UP_MIN_ANGLE.to_radians().cos()
    };
    let up = if fallback {
        let a = t0.abs();
        if a.x <= a.y && a.x <= a.z {
            DVec3::X
        } else if a.y <= a.z {
            DVec3::Y
        } else {
            DVec3::Z
        }
    } else {
        up
    };
    (unit(up - up.dot(t0) * t0), fallback)
}

/// One double-reflection step: the normal at `x1` (tangent `t1`) carried
/// from `r0` at `x0` (tangent `t0`).
pub fn reflect_step(x0: DVec3, x1: DVec3, t0: DVec3, t1: DVec3, r0: DVec3) -> DVec3 {
    let v1 = x1 - x0;
    let c1 = v1.dot(v1);
    if c1 < 1e-300 {
        return unit(r0 - r0.dot(t1) * t1);
    }
    let rl = r0 - (2. / c1) * v1.dot(r0) * v1;
    let tl = t0 - (2. / c1) * v1.dot(t0) * v1;
    let v2 = t1 - tl;
    let c2 = v2.dot(v2);
    let ri = if c2 < 1e-300 {
        rl
    } else {
        rl - (2. / c2) * v2.dot(rl) * v2
    };
    // Against rounding: exactly into the normal plane, normalized.
    unit(ri - ri.dot(t1) * t1)
}

/// Normals along `x` by double reflection, starting from `r0`.
pub fn double_reflection(x: &[DVec3], t: &[DVec3], r0: DVec3) -> Vec<DVec3> {
    let n = x.len();
    if n == 0 {
        return Vec::new();
    }
    let mut r = Vec::with_capacity(n);
    r.push(unit(r0 - r0.dot(t[0]) * t[0]));
    for i in 0..n - 1 {
        let next = reflect_step(x[i], x[i + 1], t[i], t[i + 1], r[i]);
        r.push(next);
    }
    r
}

/// Cumulative arc length, starting at 0.
pub fn arc_length(x: &[DVec3]) -> Vec<f64> {
    let mut s = Vec::with_capacity(x.len());
    let mut acc = 0.;
    for (i, p) in x.iter().enumerate() {
        if i > 0 {
            acc += (*p - x[i - 1]).length();
        }
        s.push(acc);
    }
    s
}

/// `r` turned about `t` by `deg_per_m` degrees per metre of arc length (an
/// angle against the frame, like the material frame of Discrete Elastic
/// Rods).
pub fn apply_twist(r: Vec<DVec3>, t: &[DVec3], x: &[DVec3], deg_per_m: f64) -> Vec<DVec3> {
    if deg_per_m == 0. {
        return r;
    }
    let s = arc_length(x);
    r.into_iter()
        .zip(t)
        .zip(s)
        .map(|((r, &t), s)| {
            let a = deg_per_m.to_radians() * s;
            a.cos() * r + a.sin() * t.cross(r)
        })
        .collect()
}

/// Where a path's frame came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameSource {
    /// The Up vector (rotation minimizing from there).
    Up,
    /// Normals given per point (Cable Sim's material frame).
    Sim,
    /// The parent's frame (a wire inherits the sheath's).
    Parent,
}

/// Tangents and normals for a path.
///
/// `given`: normals per point (Cable Sim's `cable_normal`). With them no
/// rotation minimizing frame is computed: they are the sim's real material
/// frame; single degenerate ones are filled by double reflection from a
/// neighbour. `r0`: a start normal instead of the Up vector.
/// Returns (tangents, normals, source, Up fell back).
pub fn path_frames(
    x: &[DVec3],
    up: DVec3,
    given: Option<&[DVec3]>,
    twist: f64,
    r0: Option<DVec3>,
) -> (Vec<DVec3>, Vec<DVec3>, FrameSource, bool) {
    let t = tangents(x);
    if let Some(given) = given.filter(|g| g.len() == x.len()) {
        let mut r: Vec<DVec3> = given
            .iter()
            .zip(&t)
            .map(|(&g, &t)| g - g.dot(t) * t)
            .collect();
        let bad: Vec<bool> = r.iter().map(|v| v.length() < 1e-6).collect();
        for v in &mut r {
            *v = unit(*v);
        }
        if let Some(first) = bad.iter().position(|b| !b) {
            for i in (0..first).rev() {
                r[i] = reflect_step(x[i + 1], x[i], t[i + 1], t[i], r[i + 1]);
            }
            for i in first + 1..x.len() {
                if bad[i] {
                    r[i] = reflect_step(x[i - 1], x[i], t[i - 1], t[i], r[i - 1]);
                }
            }
            let r = apply_twist(r, &t, x, twist);
            return (t, r, FrameSource::Sim, false);
        }
    }
    if x.is_empty() {
        return (t, Vec::new(), FrameSource::Up, false);
    }
    let mut source = FrameSource::Up;
    let mut fallback = false;
    let start = match r0.map(|r0| r0 - r0.dot(t[0]) * t[0]) {
        Some(c) if c.length() > 1e-6 => {
            source = FrameSource::Parent;
            unit(c)
        }
        _ => {
            let (s, f) = start_normal(t[0], up);
            fallback = f;
            s
        }
    };
    let r = double_reflection(x, &t, start);
    let r = apply_twist(r, &t, x, twist);
    (t, r, source, fallback)
}

/// Linear interpolation of `fp` over increasing `xp` at `x`, clamped at the
/// ends (numpy's `interp`).
pub fn interp_index(xp: &[f64], x: f64) -> (usize, f64) {
    let n = xp.len();
    if n < 2 || x <= xp[0] {
        return (0, 0.);
    }
    if x >= xp[n - 1] {
        return (n - 2, 1.);
    }
    // The last i with xp[i] <= x.
    let i = xp.partition_point(|&v| v <= x).saturating_sub(1).min(n - 2);
    let d = xp[i + 1] - xp[i];
    let f = if d > 0. { (x - xp[i]) / d } else { 0. };
    (i, f)
}

/// A centre line with frames, queried at any arc length.
#[derive(Clone, Debug)]
pub struct Centerline {
    pub x: Vec<DVec3>,
    pub radius: Vec<f64>,
    pub t: Vec<DVec3>,
    pub n: Vec<DVec3>,
    pub s: Vec<f64>,
    pub length: f64,
}

/// A point of a centre line: position, tangent, normal and radius.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub pos: DVec3,
    pub tan: DVec3,
    pub nrm: DVec3,
    pub rad: f64,
}

impl Centerline {
    pub fn new(x: Vec<DVec3>, radius: Vec<f64>, t: Vec<DVec3>, n: Vec<DVec3>) -> Self {
        let s = arc_length(&x);
        let length = s.last().copied().unwrap_or(0.);
        Self {
            x,
            radius,
            t,
            n,
            s,
            length,
        }
    }

    /// The centre line at arc length `s` (clamped to the line).
    pub fn at(&self, s: f64) -> Sample {
        if self.x.len() == 1 {
            return Sample {
                pos: self.x[0],
                tan: unit(self.t[0]),
                nrm: unit(self.n[0]),
                rad: self.radius[0],
            };
        }
        let s = s.clamp(0., self.length);
        let (i, f) = interp_index(&self.s, s);
        let lerp = |a: DVec3, b: DVec3| a + (b - a) * f;
        let pos = lerp(self.x[i], self.x[i + 1]);
        let tan = unit(lerp(self.t[i], self.t[i + 1]));
        let nrm = lerp(self.n[i], self.n[i + 1]);
        let nrm = unit(nrm - nrm.dot(tan) * tan);
        let rad = self.radius[i] + (self.radius[i + 1] - self.radius[i]) * f;
        Sample { pos, tan, nrm, rad }
    }

    pub fn at_many(&self, s: &[f64]) -> Vec<Sample> {
        s.iter().map(|&s| self.at(s)).collect()
    }

    /// The centre line through these samples.
    pub fn from_samples(samples: &[Sample]) -> Self {
        Self::new(
            samples.iter().map(|q| q.pos).collect(),
            samples.iter().map(|q| q.rad).collect(),
            samples.iter().map(|q| q.tan).collect(),
            samples.iter().map(|q| q.nrm).collect(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_straight_line_keeps_its_up_normal() {
        let x: Vec<DVec3> = (0..6).map(|i| DVec3::new(0., 0., i as f64 * 0.1)).collect();
        let (t, r, source, fallback) = path_frames(&x, DVec3::Y, None, 0., None);
        assert_eq!(source, FrameSource::Up);
        assert!(!fallback);
        for (t, r) in t.iter().zip(&r) {
            assert!((*t - DVec3::Z).length() < 1e-9);
            assert!((*r - DVec3::Y).length() < 1e-9);
        }
    }

    #[test]
    fn an_up_along_the_tangent_falls_back() {
        let (r, fallback) = start_normal(DVec3::Y, DVec3::Y);
        assert!(fallback);
        assert!(r.dot(DVec3::Y).abs() < 1e-9);
    }

    #[test]
    fn rotation_minimizing_frames_stay_perpendicular_on_a_helix() {
        let x: Vec<DVec3> = (0..80)
            .map(|i| {
                let a = i as f64 * 0.1;
                DVec3::new(a.cos(), a.sin(), a * 0.2)
            })
            .collect();
        let (t, r, _, _) = path_frames(&x, DVec3::Z, None, 0., None);
        for (t, r) in t.iter().zip(&r) {
            assert!(t.dot(*r).abs() < 1e-9);
            assert!((r.length() - 1.).abs() < 1e-9);
        }
    }

    #[test]
    fn centerline_interpolates_by_arc_length() {
        let x = vec![DVec3::ZERO, DVec3::X, DVec3::new(1., 1., 0.)];
        let t = tangents(&x);
        let n = vec![DVec3::Z; 3];
        let cl = Centerline::new(x, vec![1., 2., 3.], t, n);
        assert!((cl.length - 2.).abs() < 1e-12);
        let q = cl.at(1.5);
        assert!((q.pos - DVec3::new(1., 0.5, 0.)).length() < 1e-12);
        assert!((q.rad - 2.5).abs() < 1e-12);
    }
}
