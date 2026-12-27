//! Section cuts in renders: a box cut out of one item's surfaces on their
//! way to the renderer. The scene's meshes stay as they are.
//!
//! An item reaches the renderer as one mesh per material, and those only
//! close together, so they are cut and their cut faces filled as one
//! surface. The geometry is `operandi_core::slicing::box_cut` and
//! `section_fill`; this file carries what a render mesh holds at its
//! corners (UVs, normals, vertex maps) through the cut.
use super::RenderMesh;
use glam::{DMat4, DVec3, DVec4, Vec2, Vec3, Vec4};
use operandi_core::Result;
use operandi_core::slicing::box_cut::{Corner, Piece, Side, cut_box, section};
use operandi_core::slicing::section_fill::{Fill, fill};
use std::collections::HashMap;

/// What cutting an item gives besides its cut surfaces.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CutFaces {
    /// The filled cut face on each side of the box that has one, in the
    /// side's coordinates.
    pub faces: Vec<(Side, Fill)>,
    /// How many outlines didn't close and stayed unfilled.
    pub open: usize,
}

/// Cuts the box out of `surfaces`, all the render meshes of one item.
/// `world_to_box` takes the world to the space where the box is the cube
/// from -1 to 1. `None` when the item is nowhere near the box.
///
/// A mesh that is cut loses the points it had across an open shutter, as
/// the cut ones have no partner there: it renders without the blur of its
/// changing shape, but keeps that of its movement.
pub fn cut_item(surfaces: &mut [RenderMesh], world_to_box: &DMat4) -> Result<Option<CutFaces>> {
    let placed: Vec<(DMat4, Vec<DVec3>)> = surfaces
        .iter()
        .map(|r| {
            let to_box = *world_to_box * matrix(r.transform.as_ref());
            let points = r
                .positions
                .iter()
                .map(|p| to_box.transform_point3(Vec3::from(*p).as_dvec3()));
            (to_box, points.collect())
        })
        .collect();
    if misses_box(placed.iter().flat_map(|(_, points)| points)) {
        return Ok(None);
    }
    let mut out = CutFaces::default();
    for side in Side::ALL {
        let lines: Vec<_> = surfaces
            .iter()
            .zip(&placed)
            .flat_map(|(r, (_, points))| section(points, &r.triangles, side))
            .collect();
        let filled = fill(&lines)?;
        out.open += filled.open;
        if !filled.triangles.is_empty() {
            out.faces.push((side, filled));
        }
    }
    for (r, (to_box, points)) in surfaces.iter_mut().zip(&placed) {
        cut_surface(r, to_box, points);
    }
    Ok(Some(out))
}

/// Whether every point is past one and the same side of the box.
fn misses_box<'a>(points: impl Iterator<Item = &'a DVec3>) -> bool {
    let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    for p in points {
        low = low.min(*p);
        high = high.max(*p);
    }
    !(low.cmplt(DVec3::ONE) & high.cmpgt(DVec3::NEG_ONE)).all()
}

/// A mesh's place in the world, from its three matrix rows.
fn matrix(rows: Option<&[f32; 12]>) -> DMat4 {
    rows.map_or(DMat4::IDENTITY, |m| {
        let row = |k: usize| Vec4::from_slice(&m[k * 4..]).as_dvec4();
        DMat4::from_cols(row(0), row(1), row(2), DVec4::W).transpose()
    })
}

fn cut_surface(r: &mut RenderMesh, to_box: &DMat4, points: &[DVec3]) {
    let cut = cut_box(points, &r.triangles);
    if !cut.touched {
        return;
    }
    let mut out = RenderMesh {
        positions: r.positions.clone(),
        ..Default::default()
    };
    for &t in &cut.whole {
        out.triangles.push(r.triangles[t]);
        copy_corners(r, t, &mut out);
    }
    let from_box = to_box.inverse();
    let mut made: HashMap<[u64; 3], u32> = HashMap::new();
    for piece in &cut.pieces {
        let corners = r.triangles[piece.triangle];
        out.triangles.push(piece.corners.map(|c| {
            if let Some(k) = (0..3).find(|&k| c.weights == DVec3::AXES[k]) {
                return corners[k];
            }
            *made
                .entry(c.point.to_array().map(f64::to_bits))
                .or_insert_with(|| {
                    let place = from_box.transform_point3(c.point).as_vec3();
                    out.positions.push(place.to_array());
                    out.positions.len() as u32 - 1
                })
        }));
        blend_corners(r, piece, &mut out);
    }
    r.positions = out.positions;
    r.triangles = out.triangles;
    r.smooth = out.smooth;
    r.uvs = out.uvs;
    r.normals = out.normals;
    r.attributes = out.attributes;
    r.motion.positions.clear();
}

/// How many attributes each triangle corner of `r` carries.
fn attributes_per_corner(r: &RenderMesh) -> usize {
    r.attributes.len() / (r.triangles.len() * 3).max(1)
}

/// Triangle `t`'s own values, as they are.
fn copy_corners(r: &RenderMesh, t: usize, out: &mut RenderMesh) {
    let corners = t * 3..t * 3 + 3;
    out.smooth.extend(r.smooth.get(t));
    out.uvs
        .extend(r.uvs.get(corners.clone()).into_iter().flatten());
    out.normals
        .extend(r.normals.get(corners).into_iter().flatten());
    let n = attributes_per_corner(r) * 3;
    out.attributes.extend(&r.attributes[t * n..(t + 1) * n]);
}

/// The values of the triangle `piece` is a part of, blended at its corners.
fn blend_corners(r: &RenderMesh, piece: &Piece, out: &mut RenderMesh) {
    let first = piece.triangle * 3;
    out.smooth.extend(r.smooth.get(piece.triangle));
    let per_corner = attributes_per_corner(r);
    for Corner { weights, .. } in piece.corners {
        let w = weights.as_vec3().to_array();
        if let Some(uvs) = r.uvs.get(first..first + 3) {
            let uv: Vec2 = (0..3).map(|k| Vec2::from(uvs[k]) * w[k]).sum();
            out.uvs.push(uv.to_array());
        }
        if let Some(normals) = r.normals.get(first..first + 3) {
            let normal: Vec3 = (0..3).map(|k| Vec3::from(normals[k]) * w[k]).sum();
            out.normals.push(normal.normalize_or_zero().to_array());
        }
        for a in 0..per_corner {
            let value: Vec4 = (0..3)
                .map(|k| Vec4::from(r.attributes[(first + k) * per_corner + a]) * w[k])
                .sum();
            out.attributes.push(value.to_array());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MeshMotion;

    /// A sheet in the plane z = 0 from 0 to 4, moved by 1 in x, with UVs
    /// and one attribute that say where each corner is.
    fn sheet() -> RenderMesh {
        let positions = vec![[0., 0., 0.], [4., 0., 0.], [4., 4., 0.], [0., 4., 0.]];
        let triangles = vec![[0, 1, 2], [0, 2, 3]];
        let at = |i: &u32| -> [f32; 3] { positions[*i as usize] };
        let corners: Vec<[f32; 3]> = triangles.iter().flatten().map(at).collect();
        RenderMesh {
            uvs: corners.iter().map(|p| [p[0], p[1]]).collect(),
            attributes: corners.iter().map(|p| [p[1], p[0], 0., 1.]).collect(),
            normals: vec![[0., 0., 1.]; 6],
            smooth: vec![1, 0],
            transform: Some([1., 0., 0., 1., 0., 1., 0., 0., 0., 0., 1., 0.]),
            motion: MeshMotion {
                transforms: Vec::new(),
                positions: vec![positions.clone(); 3],
            },
            positions,
            triangles,
            ..Default::default()
        }
    }

    /// The box from `low` to `high` in the world.
    fn cutter(low: DVec3, high: DVec3) -> DMat4 {
        let (middle, half) = ((low + high) / 2., (high - low) / 2.);
        (DMat4::from_translation(middle) * DMat4::from_scale(half)).inverse()
    }

    #[test]
    fn corners_keep_their_values_through_the_cut() {
        let mut cut = [sheet()];
        let to_box = cutter(DVec3::new(2., 1., -1.), DVec3::new(3., 3., 1.));
        let faces = cut_item(&mut cut, &to_box).unwrap().unwrap();
        assert!(faces.faces.is_empty(), "a sheet has no inside");
        let [r] = &cut;
        let corners = r.triangles.len() * 3;
        assert_eq!(
            (r.uvs.len(), r.normals.len(), r.attributes.len()),
            (corners, corners, corners)
        );
        assert_eq!(r.smooth.len(), r.triangles.len());
        assert!(r.motion.positions.is_empty());
        let mut area = 0.;
        for (t, tri) in r.triangles.iter().enumerate() {
            let p = tri.map(|i| Vec3::from(r.positions[i as usize]));
            area += (p[1] - p[0]).cross(p[2] - p[0]).z / 2.;
            for (k, at) in p.iter().enumerate() {
                let (uv, a) = (r.uvs[t * 3 + k], r.attributes[t * 3 + k]);
                assert!(at.truncate().distance(Vec2::from(uv)) < 1e-5);
                assert!((a[0] - at.y).abs() < 1e-5 && (a[1] - at.x).abs() < 1e-5);
            }
        }
        assert!((area - 14.).abs() < 1e-4, "16 less a 1 x 2 hole: {area}");
    }

    #[test]
    fn an_item_away_from_the_box_is_untouched() {
        let mut far = [sheet()];
        let to_box = cutter(DVec3::new(20., 1., -1.), DVec3::new(30., 3., 1.));
        assert_eq!(cut_item(&mut far, &to_box).unwrap(), None);
        assert_eq!(far, [sheet()]);
    }

    #[test]
    fn an_item_of_two_materials_fills_as_one_solid() {
        // A block from 0 to 2, its six quads shared out over two meshes.
        let corner = |k: u32| [k & 1, k >> 1 & 1, k >> 2 & 1].map(|b| b as f32 * 2.);
        let quads = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let part = |quads: &[[u32; 4]]| RenderMesh {
            positions: (0..8).map(corner).collect(),
            triangles: quads
                .iter()
                .flat_map(|&[a, b, c, d]| [[a, b, c], [a, c, d]])
                .collect(),
            ..Default::default()
        };
        let mut block = [part(&quads[..3]), part(&quads[3..])];
        let to_box = cutter(DVec3::ONE, DVec3::splat(3.));
        let cut = cut_item(&mut block, &to_box).unwrap().unwrap();
        assert_eq!((cut.open, cut.faces.len()), (0, 3));
    }
}
