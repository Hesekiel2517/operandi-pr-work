//! The surface Grow Strands grows from (meshop_strand_grow.rs): its
//! polygons as triangles picked by area, the smooth normal and UV at a
//! root, and the values a weight map or an image gives there.
use crate::Mesh;
use crate::meshops::meshop_image_values::ImageValues;
use glam::{DVec2, DVec3};

/// Shorter than this a vector has no direction.
pub(crate) const TINY: f64 = 1.0e-12;

/// A triangle to grow from: its points, where they are among its
/// polygon's corners, and its share of the area so far.
pub(crate) struct Tri {
    pub face: usize,
    pub corners: [u32; 3],
    pub at: [usize; 3],
    pub upto: f64,
}

/// A place on the surface: where, the smooth normal, the triangle and
/// the weights of its corners.
pub(crate) struct Root {
    pub place: DVec3,
    pub normal: DVec3,
    pub tri: usize,
    pub w: [f64; 3],
}

/// Each point's weight in `mesh`'s weight map `name`; `None` without one.
pub(crate) fn point_values(mesh: &Mesh, name: &str) -> Option<Vec<f64>> {
    let map = mesh.attributes.typed_maps.get(name.trim())?;
    let fallback = if map.zero_default { 0.0 } else { 1.0 };
    let at = |v: u32| map.points.get(&v).and_then(|w| w.first().copied());
    Some(
        (0..mesh.vertices.len() as u32)
            .map(|v| at(v).unwrap_or(fallback).max(0.0))
            .collect(),
    )
}

/// The selected polygons as triangles (fans), with the area (times the
/// density's average at the corners) up to each.
pub(crate) fn triangles(mesh: &Mesh, faces: &[usize], density: Option<&[f64]>) -> Vec<Tri> {
    let mut out = Vec::new();
    let mut upto = 0.0;
    for &f in faces {
        if f >= mesh.faces.len() || mesh.is_polyline(f) {
            continue;
        }
        let v = &mesh.faces[f].vertices;
        if v.len() < 3 {
            continue;
        }
        for k in 1..v.len() - 1 {
            let corners = [v[0], v[k], v[k + 1]];
            let [a, b, c] = corners.map(|i| mesh.vertices[i as usize]);
            let dense = density.map_or(1.0, |d| {
                corners.iter().map(|&i| d[i as usize]).sum::<f64>() / 3.0
            });
            let area = 0.5 * (b - a).cross(c - a).length() * dense;
            if area > TINY {
                upto += area;
                out.push(Tri {
                    face: f,
                    corners,
                    at: [0, k, k + 1],
                    upto,
                });
            }
        }
    }
    out
}

/// Each point's normal from the polygons around it, by area.
pub(crate) fn smooth_normals(mesh: &Mesh, faces: &[usize]) -> Vec<DVec3> {
    let mut n = vec![DVec3::ZERO; mesh.vertices.len()];
    for &f in faces {
        if f >= mesh.faces.len() || mesh.is_polyline(f) {
            continue;
        }
        let v = &mesh.faces[f].vertices;
        if v.len() < 3 {
            continue;
        }
        for pair in v[1..].windows(2) {
            let (a, b, c) = (v[0], pair[0], pair[1]);
            let [pa, pb, pc] = [a, b, c].map(|i| mesh.vertices[i as usize]);
            let w = (pb - pa).cross(pc - pa);
            for i in [a, b, c] {
                n[i as usize] += w;
            }
        }
    }
    n
}

/// A place on `tris[k]` from two random numbers 0 to 1.
pub(crate) fn root_on(
    mesh: &Mesh,
    normals: &[DVec3],
    (tris, k): (&[Tri], usize),
    (mut s, mut t): (f64, f64),
) -> Root {
    if s + t > 1.0 {
        (s, t) = (1.0 - s, 1.0 - t);
    }
    let w = [1.0 - s - t, s, t];
    let [a, b, c] = tris[k].corners.map(|i| i as usize);
    let p = mesh.vertices[a] * w[0] + mesh.vertices[b] * w[1] + mesh.vertices[c] * w[2];
    let flat = (mesh.vertices[b] - mesh.vertices[a]).cross(mesh.vertices[c] - mesh.vertices[a]);
    let n = normals[a] * w[0] + normals[b] * w[1] + normals[c] * w[2];
    let n = if n.length() > TINY { n } else { flat };
    Root {
        place: p,
        normal: n.normalize_or(DVec3::Y),
        tri: k,
        w,
    }
}

/// The value `values` (one per point) has at `root`.
pub(crate) fn value_at(values: &[f64], tri: &Tri, root: &Root) -> f64 {
    let [a, b, c] = tri.corners.map(|i| values[i as usize]);
    a * root.w[0] + b * root.w[1] + c * root.w[2]
}

/// The share of strands kept at `root`: the density there over the
/// triangle's highest (1 without a density map).
pub(crate) fn kept_share(density: Option<&[f64]>, tri: &Tri, root: &Root) -> f64 {
    density.map_or(1.0, |d| {
        let most = tri
            .corners
            .iter()
            .map(|&i| d[i as usize])
            .fold(0.0, f64::max);
        if most > TINY {
            value_at(d, tri, root) / most
        } else {
            0.0
        }
    })
}

/// The UV map `name` of `mesh` (the first one when `name` is empty), if
/// it has one.
pub(crate) fn uv_map<'a>(mesh: &'a Mesh, name: &str) -> Option<&'a [Vec<Option<DVec2>>]> {
    let name = name.trim();
    let map = if name.is_empty() {
        mesh.uv_maps.values().next()
    } else {
        mesh.uv_maps.get(name)
    };
    map.map(Vec::as_slice)
}

/// The UV at `root` in `uvs` (polygon by polygon, corner by corner);
/// `None` where a corner has none.
pub(crate) fn uv_at(uvs: &[Vec<Option<DVec2>>], tri: &Tri, root: &Root) -> Option<DVec2> {
    let corners = uvs.get(tri.face)?;
    let [a, b, c] = tri.at.map(|i| corners.get(i).copied().flatten());
    Some(a? * root.w[0] + b? * root.w[1] + c? * root.w[2])
}

/// An image's brightness at `root`, over its brightest (0 where `root`
/// has no UV).
pub(crate) fn image_share(
    image: &ImageValues,
    uvs: Option<&[Vec<Option<DVec2>>]>,
    tri: &Tri,
    root: &Root,
) -> f64 {
    let Some(uv) = uvs.and_then(|uvs| uv_at(uvs, tri, root)) else {
        return 0.0;
    };
    if image.most() <= TINY {
        return 0.0;
    }
    (image.at(uv.x, uv.y) / image.most()).clamp(0.0, 1.0)
}

/// The surface's triangles in a grid of cubes, for the nearest place on
/// it to a point, so a combed strand can follow the surface's curve.
pub(crate) struct SurfaceGrid {
    cell: f64,
    cells: std::collections::HashMap<[i64; 3], Vec<usize>>,
}

/// Cubes of the grid across the surface's longest side at least.
const GRID_CELLS: f64 = 64.0;
/// How many rings of cubes round a point are searched at most.
const GRID_REACH: i64 = 24;
/// The most cubes one triangle is listed in along one side.
const MOST_SPAN: i64 = 8;

impl SurfaceGrid {
    pub(crate) fn new(mesh: &Mesh, tris: &[Tri]) -> SurfaceGrid {
        let corners = |t: &Tri| t.corners.map(|i| mesh.vertices[i as usize]);
        let (mut lo, mut hi) = (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN));
        let mut sizes = 0.0;
        for t in tris {
            let [a, b, c] = corners(t);
            let (l, h) = (a.min(b).min(c), a.max(b).max(c));
            (lo, hi) = (lo.min(l), hi.max(h));
            sizes += (h - l).max_element();
        }
        let typical = sizes / tris.len().max(1) as f64;
        let cell = typical.max((hi - lo).max_element() / GRID_CELLS).max(TINY);
        let mut cells: std::collections::HashMap<[i64; 3], Vec<usize>> = Default::default();
        for (k, t) in tris.iter().enumerate() {
            let [a, b, c] = corners(t);
            let l = key(a.min(b).min(c), cell);
            let h = key(a.max(b).max(c), cell);
            for x in l[0]..=h[0].min(l[0] + MOST_SPAN) {
                for y in l[1]..=h[1].min(l[1] + MOST_SPAN) {
                    for z in l[2]..=h[2].min(l[2] + MOST_SPAN) {
                        cells.entry([x, y, z]).or_default().push(k);
                    }
                }
            }
        }
        SurfaceGrid { cell, cells }
    }

    /// The nearest place on the surface to `p` within the grid's reach,
    /// as a root there (its smooth normal and corner weights).
    pub(crate) fn nearest(
        &self,
        mesh: &Mesh,
        normals: &[DVec3],
        tris: &[Tri],
        p: DVec3,
    ) -> Option<Root> {
        let at = key(p, self.cell);
        let mut best: Option<(f64, usize, DVec3)> = None;
        for ring in 0..=GRID_REACH {
            for cell in shell(at, ring) {
                for &k in self.cells.get(&cell).into_iter().flatten() {
                    let [a, b, c] = tris[k].corners.map(|i| mesh.vertices[i as usize]);
                    let q = crate::background_constraint::closest_on_triangle(p, a, b, c);
                    let d = q.distance_squared(p);
                    if best.is_none_or(|(e, _, _)| d < e) {
                        best = Some((d, k, q));
                    }
                }
            }
            // Anything nearer than the best so far lies within the rings
            // searched once they reach as far as it.
            if best.is_some_and(|(d, _, _)| d.sqrt() <= ring as f64 * self.cell) {
                break;
            }
        }
        let (_, k, q) = best?;
        let [a, b, c] = tris[k].corners.map(|i| mesh.vertices[i as usize]);
        let w = weights_at([a, b, c], q);
        let [na, nb, nc] = tris[k].corners.map(|i| normals[i as usize]);
        let n = na * w[0] + nb * w[1] + nc * w[2];
        let flat = (b - a).cross(c - a);
        let n = if n.length() > TINY { n } else { flat };
        Some(Root {
            place: q,
            normal: n.normalize_or(DVec3::Y),
            tri: k,
            w,
        })
    }
}

/// The cubes `ring` cubes from `at` in the grid (its own cube for 0).
fn shell(at: [i64; 3], ring: i64) -> impl Iterator<Item = [i64; 3]> {
    let span = -ring..=ring;
    span.clone()
        .flat_map(move |x| span.clone().map(move |y| (x, y)))
        .flat_map(move |(x, y)| {
            let on_side = x.abs() == ring || y.abs() == ring;
            let zs: Vec<i64> = if on_side {
                (-ring..=ring).collect()
            } else {
                vec![-ring, ring]
            };
            zs.into_iter()
                .map(move |z| [at[0] + x, at[1] + y, at[2] + z])
        })
        .filter(move |c| ring > 0 || *c == at)
}

fn key(p: DVec3, cell: f64) -> [i64; 3] {
    (p / cell).floor().as_i64vec3().to_array()
}

/// The weights of a triangle's corners at `p`, a point on it.
fn weights_at([a, b, c]: [DVec3; 3], p: DVec3) -> [f64; 3] {
    let (v0, v1, v2) = (b - a, c - a, p - a);
    let (d00, d01, d11) = (v0.dot(v0), v0.dot(v1), v1.dot(v1));
    let (d20, d21) = (v2.dot(v0), v2.dot(v1));
    let den = d00 * d11 - d01 * d01;
    if den.abs() <= TINY {
        return [1.0, 0.0, 0.0];
    }
    let v = (d11 * d20 - d01 * d21) / den;
    let w = (d00 * d21 - d01 * d20) / den;
    [1.0 - v - w, v, w]
}
