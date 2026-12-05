//! Collision shapes as polygon meshes, for viewing a run outside the
//! solver (the runner's USD layer). Operandi's USD import reads meshes but
//! not USD's Cube / Sphere / Capsule prims, so the shapes go out as meshes.

use std::f32::consts::{PI, TAU};

use crate::setup::{ColliderShape, Vec3};

/// Points around each ring of a sphere or capsule.
const RING_SEGMENTS: usize = 16;
/// Rings from pole to pole of a sphere (even, so one lies on the equator).
const LATITUDE_STEPS: usize = 8;

/// Points and polygons (counter-clockwise seen from outside).
pub(crate) struct ShapeMesh {
    pub points: Vec<Vec3>,
    pub polygons: Vec<Vec<u32>>,
}

pub(crate) fn shape_mesh(shape: &ColliderShape) -> ShapeMesh {
    match shape {
        ColliderShape::Box { half_extents } => box_mesh(*half_extents),
        ColliderShape::Sphere { radius } => round_mesh(*radius, 0.0),
        ColliderShape::Capsule {
            half_height,
            radius,
        } => round_mesh(*radius, *half_height),
        ColliderShape::ConvexHull { points } => hull_mesh(points),
        // A decomposition shows as the mesh it was made from; its pieces
        // exist only inside the solver.
        ColliderShape::TriMesh { points, triangles }
        | ColliderShape::ConvexDecomposition { points, triangles } => ShapeMesh {
            points: points.clone(),
            polygons: triangles.iter().map(|t| t.to_vec()).collect(),
        },
    }
}

/// The hull's triangles, from Parry (the same hull Rapier collides with).
fn hull_mesh(points: &[Vec3]) -> ShapeMesh {
    let input: Vec<parry3d::math::Vector> = points
        .iter()
        .map(|p| parry3d::math::Vector::new(p[0], p[1], p[2]))
        .collect();
    let (hull_points, triangles) = parry3d::transformation::convex_hull(&input);
    ShapeMesh {
        points: hull_points.iter().map(|p| [p.x, p.y, p.z]).collect(),
        polygons: triangles.iter().map(|t| t.to_vec()).collect(),
    }
}

/// Each edge of a mesh once, as point index pairs (lower first).
pub(crate) fn unique_edges(mesh: &ShapeMesh) -> Vec<(u32, u32)> {
    let mut edges: Vec<(u32, u32)> = mesh
        .polygons
        .iter()
        .flat_map(|p| (0..p.len()).map(move |k| (p[k], p[(k + 1) % p.len()])))
        .map(|(a, b)| (a.min(b), a.max(b)))
        .collect();
    edges.sort_unstable();
    edges.dedup();
    edges
}

fn box_mesh(h: Vec3) -> ShapeMesh {
    let points = (0..8)
        .map(|i| {
            let sign = |bit: usize| if i & bit != 0 { 1.0 } else { -1.0 };
            [sign(1) * h[0], sign(2) * h[1], sign(4) * h[2]]
        })
        .collect();
    // Corner index bits: 1 = +x, 2 = +y, 4 = +z.
    let polygons = vec![
        vec![1, 3, 7, 5], // +x
        vec![0, 4, 6, 2], // -x
        vec![2, 6, 7, 3], // +y
        vec![0, 1, 5, 4], // -y
        vec![4, 5, 7, 6], // +z
        vec![0, 2, 3, 1], // -z
    ];
    ShapeMesh { points, polygons }
}

/// A sphere, or a capsule along y when `half_height` > 0: the two
/// hemispheres pulled apart, joined by a band.
fn round_mesh(radius: f32, half_height: f32) -> ShapeMesh {
    // (height, ring radius) of every ring from the bottom up, poles excluded.
    let mut rings = Vec::new();
    for i in 1..LATITUDE_STEPS {
        let phi = -PI / 2.0 + PI * i as f32 / LATITUDE_STEPS as f32;
        let (sin, cos) = phi.sin_cos();
        let y = radius * sin;
        if i == LATITUDE_STEPS / 2 && half_height > 0.0 {
            rings.push((y - half_height, radius * cos));
            rings.push((y + half_height, radius * cos));
        } else {
            let shift = if i < LATITUDE_STEPS / 2 {
                -half_height
            } else {
                half_height
            };
            rings.push((y + shift, radius * cos));
        }
    }
    let mut points = vec![[0.0, -radius - half_height, 0.0]];
    for &(y, r) in &rings {
        for s in 0..RING_SEGMENTS {
            let (sin, cos) = (TAU * s as f32 / RING_SEGMENTS as f32).sin_cos();
            points.push([r * cos, y, -r * sin]);
        }
    }
    let top = points.len() as u32;
    points.push([0.0, radius + half_height, 0.0]);

    let ring_point = |ring: usize, s: usize| (1 + ring * RING_SEGMENTS + s % RING_SEGMENTS) as u32;
    let mut polygons = Vec::new();
    for s in 0..RING_SEGMENTS {
        polygons.push(vec![0, ring_point(0, s + 1), ring_point(0, s)]);
        let last = rings.len() - 1;
        polygons.push(vec![top, ring_point(last, s), ring_point(last, s + 1)]);
        for ring in 0..last {
            polygons.push(vec![
                ring_point(ring, s),
                ring_point(ring, s + 1),
                ring_point(ring + 1, s + 1),
                ring_point(ring + 1, s),
            ]);
        }
    }
    ShapeMesh { points, polygons }
}
