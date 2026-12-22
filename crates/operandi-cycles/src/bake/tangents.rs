//! A bake's tangent space normal map (bake items spec v2, section 11, for a
//! target without a tangent map).
//!
//! At each pixel the baked normal is written as red x U + green x V + blue x
//! N: U and V are the directions the target's UVs grow in, at unit length
//! and in the plane of its triangle, and N is its shading normal. They need
//! not be at right angles, and on mirrored UVs red and green still follow U
//! and V. Turning target and source together turns all of them, so the
//! picture stays the same.
use super::points::{Placed, Point, target_meshes, target_points};
use super::{BakeMeshes, BakeSetup, Baked};
use crate::{Pass, RenderMesh};
use glam::{Mat3, Vec3};

/// The normal of a surface like the target's own, as the map stores it.
pub const FLAT: [f32; 3] = [0.5, 0.5, 1.0];

/// U, V and N this close to one plane can't tell normals apart.
const FLAT_BASIS: f32 = 1e-6;

/// The tangent space normal map of a bake of `setup` that has the Normal
/// pass: values x 0.5 + 0.5, green up, [`FLAT`] where nothing was baked.
pub fn tangent_normals(meshes: &BakeMeshes, setup: &BakeSetup, baked: &Baked) -> Vec<f32> {
    let image = &baked.image;
    let normals = image.passes.iter().find(|(p, _)| *p == Pass::Normal);
    let normals = normals.map_or(&[][..], |(_, picture)| picture.as_chunks::<4>().0);
    let targets = target_meshes(meshes, setup);
    let placed: Vec<Placed> = targets.iter().map(Placed::new).collect();
    let points = target_points(meshes, setup, image.width, image.height);
    let color = |i: usize| {
        let point = points[i].filter(|_| baked.covered[i])?;
        let m = point.mesh as usize;
        let [x, y, z, _] = *normals.get(i)?;
        in_tangent_space(Vec3::new(x, y, z), basis(&targets[m], &placed[m], point)?)
    };
    let stored = |i| color(i).map_or(FLAT, |n| (n * 0.5 + 0.5).to_array());
    (0..points.len())
        .map(stored)
        .flat_map(|[r, g, b]| [r, g, b, 1.0])
        .collect()
}

/// The world's U, V and N directions at `point` of `mesh`, at unit length.
fn basis(mesh: &RenderMesh, placed: &Placed, point: Point) -> Option<Mat3> {
    let t = point.triangle as usize;
    let uvs = mesh.bake.targets.get(t)?.as_ref()?.uvs;
    let [a, b, c] = placed.corners(mesh, t);
    let (ab, ac) = (b - a, c - a);
    let (uv_ab, uv_ac) = ((uvs[1] - uvs[0]).as_vec2(), (uvs[2] - uvs[0]).as_vec2());
    // The gradients times the UV area; only its sign matters.
    let sign = uv_ab.perp_dot(uv_ac).signum();
    let along_u = (ab * uv_ac.y - ac * uv_ab.y) * sign;
    let along_v = (ac * uv_ab.x - ab * uv_ac.x) * sign;
    Some(Mat3::from_cols(
        along_u.try_normalize()?,
        along_v.try_normalize()?,
        placed.normal(mesh, point)?,
    ))
}

/// How much of each of `basis`' directions makes `normal`, at unit length.
fn in_tangent_space(normal: Vec3, basis: Mat3) -> Option<Vec3> {
    if basis.determinant().abs() < FLAT_BASIS {
        return None;
    }
    (basis.inverse() * normal).try_normalize()
}

#[cfg(test)]
#[path = "tangents_tests.rs"]
mod tests;
