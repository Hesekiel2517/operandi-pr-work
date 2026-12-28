//! Surface Generator sampling (generator.rs, RP-Q3, provisional): points
//! spread over a mesh's polygons, for an Instancer's Point Source.
//!
//! Each polygon gets about `area / spacing²` points: the whole part always,
//! the fraction by a repeatable random number. Sample `i` of polygon `f`
//! lands at a repeatable random place inside it (a triangle picked by area,
//! then a uniform point in that triangle), so every sample depends only on
//! its own polygon, its number and the Seed. A smaller Spacing keeps the
//! samples already there and adds more; editing one polygon moves only its
//! own copies.
//!
//! A smooth (subdivision) polygon's points sit on the surface the views
//! draw for it, at its display level: its samples spread over all the
//! facets it becomes, each along its facet's normal (#2790).
//!
//! Instance ids come from (polygon, sample), not from the order samples are
//! made, so ids survive changes elsewhere on the mesh (Replicators 2.0
//! spec: "surface sources derive id from what generated the point").
//!
//! With Align to Normal each copy's Y axis follows the polygon's normal and
//! its X axis the polygon's first edge, so a copy's random rotation about
//! Y spins it on the surface.
use super::point_set::PointSet;
use crate::subdivision::{self, SubdivisionSettings};
use crate::{Item, Mesh};
use glam::{DMat4, DQuat, DVec3};
use std::sync::{Arc, Mutex};

/// One fillable polygon of the source: its triangles (corner positions in
/// the mesh's own space) with running area totals, and its facets.
struct Polygon {
    face: u32,
    triangles: Vec<[DVec3; 3]>,
    /// Running area total after each triangle; the last is the area.
    cumulative: Vec<f64>,
    /// How many triangles come before the end of each facet. A plain
    /// polygon is one facet, a smooth one each piece it is drawn as.
    ends: Vec<usize>,
    facets: Vec<Facet>,
}

/// How a flat piece of a polygon is turned.
#[derive(Clone, Copy)]
struct Facet {
    normal: DVec3,
    /// The polygon's first edge, laid into the facet.
    tangent: DVec3,
}

impl Facet {
    fn new(normal: DVec3, edge: DVec3) -> Self {
        let normal = match normal.normalize_or_zero() {
            DVec3::ZERO => DVec3::Y,
            normal => normal,
        };
        let tangent = match (edge - normal * edge.dot(normal)).normalize_or_zero() {
            DVec3::ZERO => normal.any_orthonormal_vector(),
            tangent => tangent,
        };
        Self { normal, tangent }
    }
}

/// The polygons of one mesh with an area, remembered per mesh contents so
/// the panel and every evaluation of an unchanged source reuse them.
struct Polygons(Vec<Polygon>);

/// The polygons of `mesh`, on `shown`: the surface drawn for it and the
/// polygon of `mesh` each of its polygons came from (`None`: `mesh` as it
/// is).
fn polygons(mesh: &Mesh, shown: Option<&(Mesh, Vec<usize>)>) -> Polygons {
    let surface = shown.map_or(mesh, |(surface, _)| surface);
    let mut made: Vec<Option<Polygon>> = Vec::new();
    made.resize_with(mesh.faces.len(), || None);
    for f in 0..surface.faces.len() {
        let of = shown.map_or(f, |(_, sources)| sources[f]);
        add_facet(&mut made[of], (mesh, of), (surface, f));
    }
    Polygons(made.into_iter().flatten().collect())
}

/// Adds polygon `f` of `surface` to what polygon `of` of `mesh` is made
/// of; nothing when it has no area.
fn add_facet(made: &mut Option<Polygon>, (mesh, of): (&Mesh, usize), (surface, f): (&Mesh, usize)) {
    // Lines, curves and broken polygons have no surface.
    let Ok(tris) = surface.surface_triangles(f) else {
        return;
    };
    let face = &surface.faces[f];
    let corner = |c: usize| surface.vertices[face.vertices[c] as usize];
    let areas = tris.into_iter().filter_map(|[a, b, c]| {
        let (a, b, c) = (corner(a), corner(b), corner(c));
        let area = (b - a).cross(c - a).length() / 2.;
        (area.is_finite() && area > 0.).then_some(([a, b, c], area))
    });
    let mut areas = areas.peekable();
    if areas.peek().is_none() {
        return;
    }
    let polygon = made.get_or_insert_with(|| Polygon {
        face: of as u32,
        triangles: Vec::new(),
        cumulative: Vec::new(),
        ends: Vec::new(),
        facets: Vec::new(),
    });
    let mut total = polygon.cumulative.last().copied().unwrap_or(0.);
    for (triangle, area) in areas {
        total += area;
        polygon.triangles.push(triangle);
        polygon.cumulative.push(total);
    }
    let corners = &mesh.faces[of].vertices;
    let edge = mesh.vertices[corners[1] as usize] - mesh.vertices[corners[0] as usize];
    polygon.ends.push(polygon.triangles.len());
    polygon.facets.push(Facet::new(surface.normal(f), edge));
}

/// The polygons of `item`'s mesh on the surface the views draw for it.
/// The display levels count in renders too, so a copy is at one place.
fn cached(item: &Item) -> Arc<Polygons> {
    #[derive(Default)]
    struct Smooth(Mutex<Option<(SubdivisionSettings, Arc<Polygons>)>>);
    let plain = || item.mesh.shared().derived(|mesh| polygons(mesh, None));
    if !subdivision::slot_has_smooth(&item.mesh) {
        return plain();
    }
    let settings = item.subdivision.clone().unwrap_or_default();
    let memo = item.mesh.shared().derived(|_| Smooth::default());
    let mut kept = memo.0.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, made)) = kept.as_ref()
        && *at == settings
    {
        return made.clone();
    }
    // A level past the mesh size limit isn't drawn smooth either.
    let Ok(shown) = subdivision::display_surface(&item.mesh, &settings) else {
        return plain();
    };
    let made = Arc::new(polygons(&item.mesh, Some(&shown)));
    *kept = Some((settings, made.clone()));
    made
}

/// A repeatable value in [0, 1) (splitmix64), for sample `i` of polygon
/// `face`, channel `c`.
fn random(seed: u32, face: u32, i: u64, c: u64) -> f64 {
    (mix(seed, face, i, c) >> 11) as f64 / (1u64 << 53) as f64
}

pub(crate) fn mix(seed: u32, face: u32, i: u64, c: u64) -> u64 {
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

/// How many copies Surface mode makes on `item`'s mesh (before Density and the
/// copy limit).
pub fn surface_count(item: &Item, spacing: f64, seed: u32) -> u64 {
    if spacing.is_nan() || spacing <= 0. {
        return 0;
    }
    cached(item)
        .0
        .iter()
        .fold(0u64, |n, p| n.saturating_add(count(p, spacing, seed)))
}

/// Up to `limit` surface samples of `item`'s mesh, in the mesh's own space
/// (`world` left at identity).
pub fn surface_points(item: &Item, spacing: f64, seed: u32, align: bool, limit: usize) -> PointSet {
    let mut set = PointSet {
        world: DMat4::IDENTITY,
        ..Default::default()
    };
    if spacing.is_nan() || spacing <= 0. {
        return set;
    }
    let polys = cached(item);
    'polygons: for p in &polys.0 {
        let n = count(p, spacing, seed);
        let area = *p.cumulative.last().unwrap_or(&0.);
        for i in 0..n {
            if set.len() >= limit {
                break 'polygons;
            }
            let at = random(seed, p.face, i, 1) * area;
            let t = p.cumulative.partition_point(|c| *c <= at);
            let t = t.min(p.triangles.len() - 1);
            let Facet { normal, tangent } = p.facets[p.ends.partition_point(|end| *end <= t)];
            let frame = if align {
                let z = tangent.cross(normal);
                DQuat::from_mat3(&glam::DMat3::from_cols(tangent, normal, z))
            } else {
                DQuat::IDENTITY
            };
            let [a, b, c] = p.triangles[t];
            // A uniform point in the triangle (folded square).
            let (mut u, mut v) = (random(seed, p.face, i, 2), random(seed, p.face, i, 3));
            if u + v > 1. {
                (u, v) = (1. - u, 1. - v);
            }
            let point = a + (b - a) * u + (c - a) * v;
            set.push(sample_id(p.face, i), point, frame, DVec3::ONE);
            set.normals.push(normal);
        }
    }
    set
}

/// Sample `i` of polygon `face`'s instance id: below 2^53 (ids are kept as
/// whole numbers in f64 maps elsewhere), the same for any Seed and Spacing.
fn sample_id(face: u32, i: u64) -> u64 {
    mix(0, face, i, 0x5EED) >> 11
}
