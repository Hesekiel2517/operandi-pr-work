//! Automatic collision shapes: a mesh that is really a box or a sphere
//! (a subdivided cube, a UV sphere) collides as that primitive instead of
//! as a hull over every point, which is far faster for many bodies.
//!
//! Ported from aisPhysics (`solver_bullet.py`, `_primitive_from_verts`)
//! under the MIT licence; its copyright and permission notice is in
//! LICENSES/MIT-aisPhysics.txt.

use crate::setup::{ColliderShape, Pose, Vec3};

/// How far points may stray from a perfect box or sphere, as a share of
/// the shape's largest half size (aisPhysics' default, 2 %).
pub const DEFAULT_FIT_TOLERANCE: f32 = 0.02;
/// Below this a half size or radius counts as zero, metres.
const TINY: f32 = 1.0e-9;
/// A box or sphere needs at least this many points to be recognised.
const MIN_POINTS: usize = 4;
/// How much narrower than its radius a sphere's points may span along an
/// axis (a coarse UV sphere's poles and rings fall a little short).
const ROUNDNESS: f32 = 0.2;

/// The best shape for a moving body made of `points` (in the item's
/// space): a box when every point lies on the faces of the points'
/// axis-aligned bounding box, a sphere when every point is about as far
/// from their centre, else the convex hull. The pose places the shape's
/// centre in the item's space.
pub fn auto_shape(points: &[Vec3], tolerance: f32) -> (ColliderShape, Pose) {
    fit_primitive(points, tolerance).unwrap_or_else(|| {
        let hull = ColliderShape::ConvexHull {
            points: points.to_vec(),
        };
        (hull, Pose::IDENTITY)
    })
}

/// The corners of the convex hull of `points` (Parry's, the hull Rapier
/// collides with): far fewer points to copy and hash when many bodies
/// share one shape at different sizes (an Instancer's copies). Fewer than
/// four points, or a hull Parry can't build, come back as given.
pub fn hull_points(points: &[Vec3]) -> Vec<Vec3> {
    if points.len() < MIN_POINTS || points.iter().flatten().any(|v| !v.is_finite()) {
        return points.to_vec();
    }
    let input: Vec<parry3d::math::Vector> = points
        .iter()
        .map(|p| parry3d::math::Vector::new(p[0], p[1], p[2]))
        .collect();
    let (corners, _) = parry3d::transformation::convex_hull(&input);
    if corners.len() < MIN_POINTS {
        return points.to_vec();
    }
    corners.iter().map(|p| [p.x, p.y, p.z]).collect()
}

/// A box or sphere matching the points within `tolerance`, or `None`.
pub fn fit_primitive(points: &[Vec3], tolerance: f32) -> Option<(ColliderShape, Pose)> {
    if points.len() < MIN_POINTS || points.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for p in points {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    let centre: Vec3 = std::array::from_fn(|i| (lo[i] + hi[i]) * 0.5);
    let half: Vec3 = std::array::from_fn(|i| (hi[i] - lo[i]) * 0.5);
    let scale = half.iter().copied().fold(TINY, f32::max);
    let limit = tolerance * scale;

    // Box: each point is on one of the faces (subdivided boxes qualify,
    // spheres don't: most of their points sit off the faces).
    let on_a_face = |p: &Vec3| (0..3).any(|i| ((p[i] - centre[i]).abs() - half[i]).abs() < limit);
    if half.iter().all(|&h| h > limit) && points.iter().all(on_a_face) {
        let shape = ColliderShape::Box { half_extents: half };
        return Some((shape, Pose::at(centre)));
    }

    // Sphere: every point about as far from the points' mean.
    let n = points.len() as f32;
    let mean: Vec3 = std::array::from_fn(|i| points.iter().map(|p| p[i]).sum::<f32>() / n);
    let distances: Vec<f32> = points.iter().map(|p| distance(*p, mean)).collect();
    let radius = distances.iter().sum::<f32>() / n;
    let variance = distances.iter().map(|d| (d - radius).powi(2)).sum::<f32>() / n;
    // A sphere is about as wide along every axis: four corners of a flat
    // square are as far from their centre too, but make a plane, not a
    // ball.
    let round = half.iter().all(|&h| h > radius * (1.0 - ROUNDNESS));
    if radius > TINY && round && variance.sqrt() / radius < tolerance {
        return Some((ColliderShape::Sphere { radius }, Pose::at(mean)));
    }
    None
}

fn distance(a: Vec3, b: Vec3) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}
