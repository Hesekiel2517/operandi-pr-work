//! Surface as a Replicator's Point Source (RP-Q3, provisional): copies
//! spread over the source mesh's polygons instead of sitting on its points.
//!
//! Each polygon gets about `area / spacing²` copies: the whole part always,
//! the fraction by a repeatable random number. Sample `i` of polygon `f`
//! lands at a repeatable random place inside it (a triangle picked by area,
//! then a uniform point in that triangle), so every sample depends only on
//! its own polygon, its number and the Seed. A smaller Spacing keeps the
//! samples already there and adds more; editing one polygon moves only its
//! own copies.
//!
//! Instance ids come from (polygon, sample), not from the order samples are
//! made, so ids survive changes elsewhere on the mesh (Replicators 2.0
//! spec: "surface sources derive id from what generated the point").
//!
//! With Align to Normal each copy's Y axis follows the polygon's normal and
//! its X axis the polygon's first edge, so a copy's random rotation about
//! Y spins it on the surface.
use crate::Mesh;
use glam::{DMat4, DVec3};
use std::sync::Arc;

/// One fillable polygon of the source: its triangles (corner positions in
/// the mesh's own space) with running area totals, and its frame.
struct Polygon {
    face: u32,
    triangles: Vec<[DVec3; 3]>,
    /// Running area total after each triangle; the last is the area.
    cumulative: Vec<f64>,
    normal: DVec3,
    tangent: DVec3,
}

/// The polygons of one mesh with an area, remembered per mesh contents so
/// the panel and every evaluation of an unchanged source reuse them.
struct Polygons(Vec<Polygon>);

fn polygons(mesh: &Mesh) -> Polygons {
    let mut out = Vec::new();
    for (f, face) in mesh.faces.iter().enumerate() {
        // Lines, curves and broken polygons have no surface.
        let Ok(tris) = mesh.surface_triangles(f) else {
            continue;
        };
        let corner = |c: usize| mesh.vertices[face.vertices[c] as usize];
        let mut total = 0.;
        let mut triangles = Vec::with_capacity(tris.len());
        let mut cumulative = Vec::with_capacity(tris.len());
        for [a, b, c] in tris {
            let (a, b, c) = (corner(a), corner(b), corner(c));
            let area = (b - a).cross(c - a).length() / 2.;
            if !area.is_finite() || area <= 0. {
                continue;
            }
            total += area;
            triangles.push([a, b, c]);
            cumulative.push(total);
        }
        if triangles.is_empty() {
            continue;
        }
        let normal = mesh.normal(f).normalize_or_zero();
        let normal = if normal == DVec3::ZERO {
            DVec3::Y
        } else {
            normal
        };
        let edge = corner(1) - corner(0);
        let tangent = (edge - normal * edge.dot(normal)).normalize_or_zero();
        let tangent = if tangent == DVec3::ZERO {
            normal.any_orthonormal_vector()
        } else {
            tangent
        };
        out.push(Polygon {
            face: f as u32,
            triangles,
            cumulative,
            normal,
            tangent,
        });
    }
    Polygons(out)
}

fn cached(mesh: &crate::MeshSlot) -> Arc<Polygons> {
    mesh.shared().derived(polygons)
}

/// A repeatable value in [0, 1) (splitmix64), for sample `i` of polygon
/// `face`, channel `c`.
fn random(seed: u32, face: u32, i: u64, c: u64) -> f64 {
    (mix(seed, face, i, c) >> 11) as f64 / (1u64 << 53) as f64
}

fn mix(seed: u32, face: u32, i: u64, c: u64) -> u64 {
    let mut z = (seed as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add((face as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93))
        .wrapping_add(i.wrapping_mul(0xBF58_476D_1CE4_E5B9))
        .wrapping_add(c.wrapping_mul(0x94D0_49BB_1331_11EB));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// How many samples polygon `p` gets at `spacing`.
fn count(p: &Polygon, spacing: f64, seed: u32) -> u64 {
    let area = *p.cumulative.last().unwrap_or(&0.);
    let expected = area / (spacing * spacing);
    if !expected.is_finite() {
        return 0;
    }
    let whole = expected.floor();
    let extra = random(seed, p.face, u64::MAX, 0) < expected - whole;
    // Past u64 is far past any limit; saturate.
    (whole.min(u64::MAX as f64 / 2.) as u64).saturating_add(extra as u64)
}

/// How many copies Surface mode makes on `mesh` (before Density and the
/// copy limit).
pub fn surface_count(mesh: &crate::MeshSlot, spacing: f64, seed: u32) -> u64 {
    if spacing.is_nan() || spacing <= 0. {
        return 0;
    }
    cached(mesh)
        .0
        .iter()
        .fold(0u64, |n, p| n.saturating_add(count(p, spacing, seed)))
}

/// Up to `limit` surface samples of `mesh`: each one's transform in the
/// mesh's own space and its instance id.
pub fn surface_points(
    mesh: &crate::MeshSlot,
    spacing: f64,
    seed: u32,
    align: bool,
    limit: usize,
) -> (Vec<DMat4>, Vec<u64>) {
    let mut places = Vec::new();
    let mut ids = Vec::new();
    if spacing.is_nan() || spacing <= 0. {
        return (places, ids);
    }
    let polys = cached(mesh);
    'polygons: for p in &polys.0 {
        let n = count(p, spacing, seed);
        let area = *p.cumulative.last().unwrap_or(&0.);
        let frame = if align {
            let z = p.tangent.cross(p.normal);
            DMat4::from_cols(
                p.tangent.extend(0.),
                p.normal.extend(0.),
                z.extend(0.),
                glam::DVec4::W,
            )
        } else {
            DMat4::IDENTITY
        };
        for i in 0..n {
            if places.len() >= limit {
                break 'polygons;
            }
            let at = random(seed, p.face, i, 1) * area;
            let t = p
                .cumulative
                .iter()
                .position(|c| at < *c)
                .unwrap_or(p.triangles.len() - 1);
            let [a, b, c] = p.triangles[t];
            // A uniform point in the triangle (folded square).
            let (mut u, mut v) = (random(seed, p.face, i, 2), random(seed, p.face, i, 3));
            if u + v > 1. {
                (u, v) = (1. - u, 1. - v);
            }
            let point = a + (b - a) * u + (c - a) * v;
            let mut m = frame;
            m.w_axis = point.extend(1.);
            places.push(m);
            ids.push(sample_id(p.face, i));
        }
    }
    (places, ids)
}

/// Sample `i` of polygon `face`'s instance id: below 2^53 (ids are kept as
/// whole numbers in f64 maps elsewhere), the same for any Seed and Spacing.
fn sample_id(face: u32, i: u64) -> u64 {
    mix(0, face, i, 0x5EED) >> 11
}
