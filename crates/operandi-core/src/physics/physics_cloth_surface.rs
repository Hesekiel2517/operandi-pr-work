//! A cloth's pinned points riding on another item's surface as it
//! changes shape (Ride On, physics stage 6, core side): hair rooted on a
//! skinned or morphed head, a dress stitched to a body. Each pinned point
//! is bound to the nearest triangle of the surface as it is evaluated at
//! the solver's start frame (keys, rig, Mesh Stacks and morphs), by where
//! on the triangle and how far off it; every frame the surface is
//! evaluated again and the point follows its triangle, turned with it.
//! The physics crate gets the result as `operandi_physics::SurfaceTrack`.
use glam::{DMat3, DQuat, DVec3};
use operandi_physics as op;

use crate::meshops::evaluate::{Purpose, evaluate};
use crate::{Mesh, Result, Scene};

/// Shorter than this a triangle has no direction.
const TINY: f64 = 1.0e-12;

/// One point bound to a triangle: its corners, where on it (barycentric)
/// and its offset in the triangle's frame.
struct Bound {
    corners: [u32; 3],
    weights: [f64; 3],
    offset: DVec3,
    /// The triangle's frame at the start, undone.
    start: DQuat,
}

/// Gives cloth `cloth` a surface track riding on item `surface`, from
/// the solver's start to end frame. Nothing to do without pinned points.
pub(crate) fn add_surface_track(
    scene: &Scene,
    cloth: &mut op::ClothDesc,
    surface: u64,
    (first, last): (i32, i32),
) -> Result<()> {
    if cloth.pinned.is_empty() {
        return Ok(());
    }
    let runtime = crate::mesh_stack::Runtime::default();
    let eval = crate::eval_state::EvalState::default();
    let rate = scene.time.rate;
    let mut bound: Vec<Bound> = Vec::new();
    let mut frames = Vec::new();
    for frame in first..=last {
        let tick = rate.tick_of(frame.into());
        let posed = crate::animation::evaluate_at(scene, tick);
        let shown = evaluate(&posed, &runtime, &eval, tick, Purpose::Final);
        let points = world_points(&shown, surface)?;
        let item = shown.item(surface).ok_or("the Ride On item is gone")?;
        if bound.is_empty() {
            let tris = triangles(&item.mesh);
            if tris.is_empty() {
                return Err("the Ride On item has no polygons".into());
            }
            bound = (cloth.pinned.iter())
                .map(|&p| {
                    bind(
                        DVec3::from(cloth.points[p as usize].map(f64::from)),
                        &points,
                        &tris,
                    )
                })
                .collect();
        }
        let poses = (bound.iter())
            .map(|b| follow(b, &points))
            .collect::<Option<Vec<_>>>()
            .ok_or("the Ride On item changes its points while it plays")?;
        frames.push(poses);
    }
    cloth.surface = Some(op::SurfaceTrack {
        points: cloth.pinned.clone(),
        first_frame: first,
        frames,
    });
    Ok(())
}

/// Item `id`'s points in world space.
fn world_points(scene: &Scene, id: u64) -> Result<Vec<DVec3>> {
    let world = scene.world_matrix(id)?;
    let item = scene.item(id).ok_or("the Ride On item is gone")?;
    Ok((item.mesh.vertices.iter())
        .map(|p| world.transform_point3(*p))
        .collect())
}

/// The polygons of `mesh` as triangles (fans).
fn triangles(mesh: &Mesh) -> Vec<[u32; 3]> {
    let mut out = Vec::new();
    for (f, face) in mesh.faces.iter().enumerate() {
        if mesh.is_polyline(f) || face.vertices.len() < 3 {
            continue;
        }
        let v = &face.vertices;
        out.extend(v[1..].windows(2).map(|pair| [v[0], pair[0], pair[1]]));
    }
    out
}

/// A triangle's frame: along its first edge, across, and its normal.
fn frame(a: DVec3, b: DVec3, c: DVec3) -> DQuat {
    let along = (b - a).normalize_or(DVec3::X);
    let normal = (b - a).cross(c - a).normalize_or(DVec3::Y);
    let across = normal.cross(along);
    DQuat::from_mat3(&DMat3::from_cols(along, across, normal)).normalize()
}

/// `p` bound to the nearest of `tris`.
fn bind(p: DVec3, points: &[DVec3], tris: &[[u32; 3]]) -> Bound {
    let corners_of = |t: &[u32; 3]| t.map(|i| points[i as usize]);
    let (corners, weights, near) = (tris.iter())
        .filter(|t| t.iter().all(|&i| (i as usize) < points.len()))
        .map(|t| {
            let [a, b, c] = corners_of(t);
            let w = nearest_weights(p, a, b, c);
            (*t, w, a * w[0] + b * w[1] + c * w[2])
        })
        .min_by(|x, y| x.2.distance_squared(p).total_cmp(&y.2.distance_squared(p)))
        .expect("checked for triangles");
    let [a, b, c] = corners_of(&corners);
    let start = frame(a, b, c).conjugate();
    Bound {
        corners,
        weights,
        offset: start * (p - near),
        start,
    }
}

/// Where bound point `b` is on the surface's `points` now, and how far
/// its triangle has turned since the start; `None` when a corner is gone.
fn follow(b: &Bound, points: &[DVec3]) -> Option<op::Pose> {
    let [a, bb, c] = [0, 1, 2].map(|k| points.get(b.corners[k] as usize).copied());
    let (a, bb, c) = (a?, bb?, c?);
    let w = b.weights;
    let turn = frame(a, bb, c);
    let at = a * w[0] + bb * w[1] + c * w[2] + turn * b.offset;
    let since = (turn * b.start).normalize();
    Some(op::Pose {
        position: at.as_vec3().to_array(),
        rotation: since.as_quat().to_array(),
    })
}

/// The barycentric weights of the point of triangle abc nearest `p`
/// (Ericson, Real-Time Collision Detection §5.1.5).
fn nearest_weights(p: DVec3, a: DVec3, b: DVec3, c: DVec3) -> [f64; 3] {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return [0.0, 1.0, 0.0];
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return [1.0 - v, v, 0.0];
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return [0.0, 0.0, 1.0];
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return [1.0 - w, 0.0, w];
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return [0.0, 1.0 - w, w];
    }
    let total = va + vb + vc;
    if total.abs() <= TINY {
        return [1.0, 0.0, 0.0];
    }
    let (v, w) = (vb / total, vc / total);
    [1.0 - v - w, v, w]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weights_find_the_nearest_point_inside_and_on_an_edge() {
        let (a, b, c) = (DVec3::ZERO, DVec3::X, DVec3::Y);
        let w = nearest_weights(DVec3::new(0.25, 0.25, 1.0), a, b, c);
        assert!((w[1] - 0.25).abs() < 1e-12 && (w[2] - 0.25).abs() < 1e-12);
        let w = nearest_weights(DVec3::new(0.5, -1.0, 0.0), a, b, c);
        assert!((w[0] - 0.5).abs() < 1e-12 && w[2] == 0.0);
    }

    #[test]
    fn a_bound_point_turns_and_moves_with_its_triangle() {
        let tri = [DVec3::ZERO, DVec3::X, DVec3::Z];
        let p = DVec3::new(0.2, 0.1, 0.2);
        let b = bind(p, &tri, &[[0, 2, 1]]);
        let stay = follow(&b, &tri).unwrap();
        assert!(DVec3::from(stay.position.map(f64::from)).distance(p) < 1e-6);
        // The triangle turns a quarter about Z and moves up.
        let turn = DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2);
        let moved: Vec<DVec3> = tri.iter().map(|q| turn * *q + DVec3::Y).collect();
        let now = follow(&b, &moved).unwrap();
        let want = turn * p + DVec3::Y;
        assert!(DVec3::from(now.position.map(f64::from)).distance(want) < 1e-6);
        let r = DQuat::from_array(now.rotation.map(f64::from));
        // Stored as f32: compare where it turns two directions to.
        for d in [DVec3::X, DVec3::Y] {
            let off = (r * d).distance(turn * d);
            assert!(off < 1e-5, "it turns as the triangle does: {off}");
        }
    }
}
