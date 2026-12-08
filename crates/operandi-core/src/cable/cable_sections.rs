//! Ring positions per cable path (Cable Geometry).
//!
//! Ported from qkCableKit `libs/qkcable/geo/sections.py` (MIT, Copyright (c)
//! 2026 Leonard Billeke; notice in `docs/licenses/qkcablekit/LICENSE`).
//!
//! Fixed topology: the ring count depends only on the input point count and
//! the settings, never on positions: (input points − 1) × Subdivide + 1.
use glam::DVec3;

/// Centripetal Catmull-Rom (Yuksel, Schaefer, Keyser).
const ALPHA: f64 = 0.5;

/// A path refined by [`refine`]: points, radius and the optional normals.
pub struct Refined {
    pub points: Vec<DVec3>,
    pub radius: Vec<f64>,
    pub normals: Option<Vec<DVec3>>,
}

/// Centripetal Catmull-Rom through all points, `sub` pieces per segment
/// (Barry-Goldman pyramid): of the parametrizations from uniform to chordal
/// only the centripetal one forms neither cusps nor loops in a segment. The
/// curve passes through every input point. Radius and normals are carried
/// linearly in the segment parameter.
pub fn refine(points: &[DVec3], radius: &[f64], normals: Option<&[DVec3]>, sub: usize) -> Refined {
    let n = points.len();
    if sub <= 1 || n < 2 {
        return Refined {
            points: points.to_vec(),
            radius: radius.to_vec(),
            normals: normals.map(<[DVec3]>::to_vec),
        };
    }
    let mut ext = Vec::with_capacity(n + 2);
    ext.push(2. * points[0] - points[1]);
    ext.extend_from_slice(points);
    ext.push(2. * points[n - 1] - points[n - 2]);
    let mut out = Vec::with_capacity((n - 1) * sub + 1);
    for i in 0..n - 1 {
        let (p0, p1, p2, p3) = (ext[i], ext[i + 1], ext[i + 2], ext[i + 3]);
        let d01 = (p1 - p0).length().powf(ALPHA).max(1e-12);
        let d12 = (p2 - p1).length().powf(ALPHA).max(1e-12);
        let d23 = (p3 - p2).length().powf(ALPHA).max(1e-12);
        let (t0, t1) = (0., d01);
        let (t2, t3) = (t1 + d12, t1 + d12 + d23);
        for k in 0..sub {
            let u = k as f64 / sub as f64;
            let tt = t1 + (t2 - t1) * u;
            let a1 = (t1 - tt) / (t1 - t0) * p0 + (tt - t0) / (t1 - t0) * p1;
            let a2 = (t2 - tt) / (t2 - t1) * p1 + (tt - t1) / (t2 - t1) * p2;
            let a3 = (t3 - tt) / (t3 - t2) * p2 + (tt - t2) / (t3 - t2) * p3;
            let b1 = (t2 - tt) / (t2 - t0) * a1 + (tt - t0) / (t2 - t0) * a2;
            let b2 = (t3 - tt) / (t3 - t1) * a2 + (tt - t1) / (t3 - t1) * a3;
            out.push((t2 - tt) / (t2 - t1) * b1 + (tt - t1) / (t2 - t1) * b2);
        }
    }
    out.push(points[n - 1]);
    let lerp_f = |a: &[f64]| {
        let mut v = Vec::with_capacity(out.len());
        for i in 0..n - 1 {
            for k in 0..sub {
                let w = k as f64 / sub as f64;
                v.push(a[i] * (1. - w) + a[i + 1] * w);
            }
        }
        v.push(a[n - 1]);
        v
    };
    let radius = lerp_f(radius);
    let normals = normals.map(|a| {
        let mut v = Vec::with_capacity(out.len());
        for i in 0..n - 1 {
            for k in 0..sub {
                let w = k as f64 / sub as f64;
                v.push(a[i] * (1. - w) + a[i + 1] * w);
            }
        }
        v.push(a[n - 1]);
        v
    });
    Refined {
        points: out,
        radius,
        normals,
    }
}

/// Fixed topology keeps duplicate points (the point count must not change)
/// but moves each along the last direction, by 1% of the radius and at
/// least 2 µm: smaller, the ring degenerates in the viewport's float32.
/// Returns how many moved.
pub fn separate_duplicates(x: &mut [DVec3], radius: &[f64]) -> usize {
    let mut moved = 0;
    for i in 1..x.len() {
        let eps = (0.01 * radius[i.min(radius.len() - 1)]).max(2e-6);
        let d = x[i] - x[i - 1];
        if d.dot(d) >= eps * eps {
            continue;
        }
        let mut direction = None;
        for j in (1..i).rev() {
            let dj = x[j] - x[j - 1];
            if dj.dot(dj) > 0. {
                direction = Some(dj.normalize());
                break;
            }
        }
        if direction.is_none() {
            for j in i + 1..x.len() {
                let dj = x[j] - x[i - 1];
                if dj.dot(dj) > 0. {
                    direction = Some(dj.normalize());
                    break;
                }
            }
        }
        x[i] = x[i - 1] + eps * direction.unwrap_or(DVec3::X);
        moved += 1;
    }
    moved
}

/// What a tube's polygons become.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OutputKind {
    /// Plain polygons.
    #[default]
    Faces,
    /// Subdivision surface polygons.
    Subd,
    /// Catmull-Clark polygons.
    CatmullClark,
}

/// The factor on a ring's radius so the tube meets the target radius.
///
/// Faces: area preserving, √(2π / (n sin(2π/n))). Under subdivision: the
/// Catmull-Clark limit of a straight regular cylinder sits at
/// r (2 + cos(2π/n)) / 3, so the factor is 3 / (2 + cos(2π/n)).
pub fn radius_factor(kind: OutputKind, sides: usize) -> f64 {
    let a = std::f64::consts::TAU / sides as f64;
    match kind {
        OutputKind::Faces => (a / a.sin()).sqrt(),
        _ => 3. / (2. + a.cos()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refine_passes_through_every_point_and_counts_rings() {
        let p = vec![
            DVec3::ZERO,
            DVec3::new(1., 0., 0.),
            DVec3::new(1., 1., 0.),
            DVec3::new(2., 1., 0.5),
        ];
        let r = refine(&p, &[1., 2., 3., 4.], None, 4);
        assert_eq!(r.points.len(), 13);
        for (i, q) in p.iter().enumerate() {
            assert!((r.points[i * 4] - *q).length() < 1e-12);
        }
        assert!((r.radius[2] - 1.5).abs() < 1e-12);
    }

    #[test]
    fn duplicates_move_a_little() {
        let mut x = vec![DVec3::ZERO, DVec3::X, DVec3::X];
        let moved = separate_duplicates(&mut x, &[0.001; 3]);
        assert_eq!(moved, 1);
        assert!(x[2].x > 1.);
    }

    #[test]
    fn subdivided_rings_reach_the_radius() {
        let f = radius_factor(OutputKind::CatmullClark, 4);
        assert!((f - 1.5).abs() < 1e-12);
        assert!(radius_factor(OutputKind::Faces, 12) > 1.);
    }
}
