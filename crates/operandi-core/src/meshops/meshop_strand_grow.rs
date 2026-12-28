//! Grow Strands as a Mesh Stack op (`strand.grow`, Operandi's own id):
//! strands grown out of the surface, for hair, fur, grass or cables that
//! a cloth simulates as strands (physics_strands.rs).
//!
//! Roots are scattered over the selected polygons (all of them without a
//! selection) by area, from the seed, so the same settings always give
//! the same strands; with a Density Map, by area times the map's weight.
//! Each strand leaves its root along the surface's smooth normal, leans
//! towards −Y by Lean along its length, and winds round its own line by
//! Curl Radius and Curl Turns. Clump then gathers strands towards clump
//! centres, more at the tips, and Frizz shakes their points at random,
//! more at the tips. Each strand is one open polyline of Segments spans;
//! the root is its first point.
//!
//! Weight maps that come with it: "Strand Roots" (1 on each root, for
//! attaching the roots to a body), "Strand Along" (0 at the root to 1 at
//! the tip) and, with Guide Every above 0, "Strand Guides" (1 on the
//! roots of every Nth strand: a cloth simulates those and the rest follow
//! them). With Pin Roots each root and the point after it are also
//! weighted in the cloth's Pin map, so they ride on the item and hold the
//! strand's direction.
//!
//! Our own design. Names and defaults are provisional (PHYS-Q15).
use crate::curves::CurveKind;
use crate::mesh_stack_builtin::{check, count, distance};
use crate::meshop_curve_common::push_curve;
use crate::meshop_types::{Field, FieldKind, OpContext, OpDef, Typed, TypedOp};
use crate::{Mesh, Result, TypedMap};
use glam::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

pub const ID: &str = "strand.grow";
/// The weight map of the roots.
pub const ROOTS_MAP: &str = "Strand Roots";
/// The weight map of the distance along each strand, 0 to 1.
pub const ALONG_MAP: &str = "Strand Along";
/// The weight map of the guide strands' roots.
pub const GUIDES_MAP: &str = "Strand Guides";
/// The most strands one op grows.
const MOST_STRANDS: u32 = 200_000;
/// The most spans a strand has.
const MOST_SEGMENTS: u32 = 256;
/// Shorter than this a vector has no direction.
const TINY: f64 = 1.0e-12;
/// With a Density Map a root that lands where the map is low may be
/// turned down; this many tries per strand at most.
const DENSITY_TRIES: usize = 8;
/// The share of a strand's length its curl grows in over, so the root
/// leaves the surface along the normal.
const CURL_RAMP: f64 = 0.1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
pub struct StrandGrowOp {
    /// How many strands.
    pub count: u32,
    /// Each strand's length, metres.
    pub length: f64,
    /// Up to this share shorter, at random.
    pub length_random: f64,
    /// Spans per strand.
    pub segments: u32,
    /// How far each strand turns from the normal towards −Y by its tip,
    /// 0 to 1.
    pub lean: f64,
    /// The radius strands wind round their line by, metres (0: straight).
    pub curl_radius: f64,
    /// How many times a strand winds round over its length.
    pub curl_turns: f64,
    /// A weight map of the surface: where it is higher, more strands grow
    /// (empty: evenly).
    pub density_map: String,
    /// Every this-many-th strand is a guide (0: no guides).
    pub guide_every: u32,
    /// How many clump centres without guides (with guides, the guides
    /// are the centres; 0: none).
    pub clumps: u32,
    /// How far strands gather to their clump centre by the tip, 0 to 1.
    pub clump: f64,
    /// How far, at most, each point is shaken at random by the tip.
    pub frizz: f64,
    pub seed: u32,
    /// Keep the polygons the strands grow from.
    pub keep_surface: bool,
    /// Weight roots in the Pin map.
    pub pin_roots: bool,
}

impl Default for StrandGrowOp {
    /// Provisional: a sparse short fur.
    fn default() -> Self {
        Self {
            count: 200,
            length: 0.1,
            length_random: 0.2,
            segments: 12,
            lean: 0.0,
            curl_radius: 0.0,
            curl_turns: 3.0,
            density_map: String::new(),
            guide_every: 0,
            clumps: 0,
            clump: 0.0,
            frizz: 0.0,
            seed: 1,
            keep_surface: true,
            pin_roots: false,
        }
    }
}

/// A small deterministic random stream (SplitMix64).
struct Stream(u64);

impl Stream {
    fn new(seed: u32, salt: u64) -> Stream {
        Stream((u64::from(seed) ^ salt).wrapping_mul(0x2545_F491_4F6C_DD1D))
    }

    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 11) as f64 / (1u64 << 53) as f64
    }

    /// A random vector, each part −1 to 1.
    fn vector(&mut self) -> DVec3 {
        DVec3::new(self.next(), self.next(), self.next()) * 2.0 - DVec3::ONE
    }
}

/// A triangle to grow from: its corners and its share of the area so far.
struct Tri {
    corners: [u32; 3],
    upto: f64,
}

impl TypedOp for StrandGrowOp {
    fn run(&self, ctx: &OpContext) -> Result<Mesh> {
        let input = ctx.input;
        let chosen = ctx.chosen()?;
        let faces: Vec<usize> = if chosen.is_empty() {
            (0..input.faces.len()).collect()
        } else {
            chosen.iter().map(|&f| f as usize).collect()
        };
        let density = density_of(input, &self.density_map);
        let tris = triangles(input, &faces, density.as_deref());
        let mut out = if self.keep_surface {
            input.clone()
        } else {
            Mesh::default()
        };
        if tris.last().is_none_or(|t| t.upto <= TINY) {
            return Ok(out);
        }
        let mut strands = self.grow(input, &faces, &tris, density.as_deref());
        self.gather(&mut strands);
        self.shake(&mut strands);
        self.write(&mut out, &strands);
        Ok(out)
    }
}

impl StrandGrowOp {
    /// Every strand's points, root first.
    fn grow(
        &self,
        input: &Mesh,
        faces: &[usize],
        tris: &[Tri],
        density: Option<&[f64]>,
    ) -> Vec<Vec<DVec3>> {
        let total = tris.last().map_or(0.0, |t| t.upto);
        let normals = smooth_normals(input, faces);
        let segments = self.segments.clamp(1, MOST_SEGMENTS);
        let want = self.count.min(MOST_STRANDS) as usize;
        let mut random = Stream::new(self.seed, 0);
        let mut out = Vec::with_capacity(want);
        for _ in 0..want * DENSITY_TRIES {
            if out.len() == want {
                break;
            }
            let pick = random.next() * total;
            let k = tris.partition_point(|t| t.upto < pick).min(tris.len() - 1);
            let (root, normal, keep) = root_on(input, &normals, &tris[k], density, &mut random);
            let long = self.length * (1.0 - self.length_random.clamp(0.0, 1.0) * random.next());
            let phase = random.next() * std::f64::consts::TAU;
            if random.next() <= keep {
                out.push(self.strand(root, normal, (long, phase), segments));
            }
        }
        out
    }

    /// One strand's points from `root` leaving along `normal`, `long`
    /// metres, its curl starting at `phase`.
    fn strand(
        &self,
        root: DVec3,
        normal: DVec3,
        (long, phase): (f64, f64),
        segments: u32,
    ) -> Vec<DVec3> {
        let step = long / f64::from(segments);
        let side = normal.any_orthonormal_vector();
        let other = normal.cross(side);
        let lean = self.lean.clamp(0.0, 1.0);
        let mut line = root;
        let mut points = Vec::with_capacity(segments as usize + 1);
        for i in 0..=segments {
            let u = f64::from(i) / f64::from(segments);
            let ramp = (u / CURL_RAMP).min(1.0);
            let angle = phase + self.curl_turns * std::f64::consts::TAU * u;
            let curl = (side * angle.cos() + other * angle.sin()) * (self.curl_radius * ramp);
            points.push(line + curl);
            let dir = (normal * (1.0 - lean * u) + DVec3::NEG_Y * (lean * u)).normalize_or(normal);
            line += dir * step;
        }
        points
    }

    /// The clump centres: the guides, else the first Clumps strands.
    fn centres(&self, count: usize) -> Vec<usize> {
        match (self.guide_every, self.clumps) {
            (0, n) => (0..count.min(n as usize)).collect(),
            (every, _) => (0..count).step_by(every as usize).collect(),
        }
    }

    /// Pulls each strand towards its nearest clump centre (moved so their
    /// roots meet), by Clump at the tip and less towards the root.
    fn gather(&self, strands: &mut [Vec<DVec3>]) {
        let share = self.clump.clamp(0.0, 1.0);
        let centres = self.centres(strands.len());
        if share <= 0.0 || centres.is_empty() {
            return;
        }
        let shapes: Vec<Vec<DVec3>> = centres.iter().map(|&c| strands[c].clone()).collect();
        for (i, strand) in strands.iter_mut().enumerate() {
            if centres.binary_search(&i).is_ok() {
                continue;
            }
            let root = strand[0];
            let near = |c: &&Vec<DVec3>| c[0].distance_squared(root);
            let Some(centre) = shapes.iter().min_by(|a, b| near(a).total_cmp(&near(b))) else {
                continue;
            };
            let n = (strand.len() - 1).max(1) as f64;
            for (k, p) in strand.iter_mut().enumerate().skip(1) {
                let Some(c) = centre.get(k) else {
                    break;
                };
                let target = *c - centre[0] + root;
                *p += (target - *p) * (share * k as f64 / n);
            }
        }
    }

    /// Shakes each point (the roots excepted) at random by up to Frizz,
    /// growing towards the tip.
    fn shake(&self, strands: &mut [Vec<DVec3>]) {
        if self.frizz <= 0.0 {
            return;
        }
        let mut random = Stream::new(self.seed, 0x5EED_F122);
        for strand in strands {
            let n = (strand.len() - 1).max(1) as f64;
            for (k, p) in strand.iter_mut().enumerate().skip(1) {
                *p += random.vector() * (self.frizz * k as f64 / n);
            }
        }
    }

    /// The strands as polylines of `out`, with their weight maps.
    fn write(&self, out: &mut Mesh, strands: &[Vec<DVec3>]) {
        let (mut roots, mut pins) = (BTreeMap::new(), Vec::new());
        let (mut guides, mut along) = (BTreeMap::new(), BTreeMap::new());
        for (s, points) in strands.iter().enumerate() {
            let first = out.vertices.len() as u32;
            push_curve(out, points, CurveKind::Line, false, None);
            roots.insert(first, vec![1.0]);
            pins.extend([first, first + 1]);
            if self.guide_every > 0 && s % self.guide_every as usize == 0 {
                guides.insert(first, vec![1.0]);
            }
            let n = (points.len() - 1).max(1) as f64;
            for k in 0..points.len() {
                along.insert(first + k as u32, vec![k as f64 / n]);
            }
        }
        weight(out, ROOTS_MAP, roots);
        weight(out, ALONG_MAP, along);
        weight(out, GUIDES_MAP, guides);
        if self.pin_roots {
            crate::physics_cloth::set_weights(out, crate::physics_cloth::PIN_MAP, &pins, true);
        }
    }
}

/// Each point's weight in `mesh`'s weight map `name`; `None` without one.
fn density_of(mesh: &Mesh, name: &str) -> Option<Vec<f64>> {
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
fn triangles(mesh: &Mesh, faces: &[usize], density: Option<&[f64]>) -> Vec<Tri> {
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
        for pair in v[1..].windows(2) {
            let corners = [v[0], pair[0], pair[1]];
            let [a, b, c] = corners.map(|i| mesh.vertices[i as usize]);
            let dense = density.map_or(1.0, |d| {
                corners.iter().map(|&i| d[i as usize]).sum::<f64>() / 3.0
            });
            let area = 0.5 * (b - a).cross(c - a).length() * dense;
            if area > TINY {
                upto += area;
                out.push(Tri { corners, upto });
            }
        }
    }
    out
}

/// Each point's normal from the polygons around it, by area.
fn smooth_normals(mesh: &Mesh, faces: &[usize]) -> Vec<DVec3> {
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

/// A random place on `tri`, the smooth normal there, and the chance to
/// keep a strand there: the density there over the triangle's highest
/// (1 without a density map).
fn root_on(
    mesh: &Mesh,
    normals: &[DVec3],
    tri: &Tri,
    density: Option<&[f64]>,
    random: &mut Stream,
) -> (DVec3, DVec3, f64) {
    let (mut s, mut t) = (random.next(), random.next());
    if s + t > 1.0 {
        (s, t) = (1.0 - s, 1.0 - t);
    }
    let w = [1.0 - s - t, s, t];
    let [a, b, c] = tri.corners.map(|i| i as usize);
    let p = mesh.vertices[a] * w[0] + mesh.vertices[b] * w[1] + mesh.vertices[c] * w[2];
    let flat = (mesh.vertices[b] - mesh.vertices[a]).cross(mesh.vertices[c] - mesh.vertices[a]);
    let n = normals[a] * w[0] + normals[b] * w[1] + normals[c] * w[2];
    let n = if n.length() > TINY { n } else { flat };
    let keep = density.map_or(1.0, |d| {
        let most = d[a].max(d[b]).max(d[c]);
        if most > TINY {
            (d[a] * w[0] + d[b] * w[1] + d[c] * w[2]) / most
        } else {
            0.0
        }
    });
    (p, n.normalize_or(DVec3::Y), keep)
}

/// Sets weight map `name` of `mesh` to `points`.
fn weight(mesh: &mut Mesh, name: &str, points: BTreeMap<u32, Vec<f64>>) {
    if points.is_empty() {
        return;
    }
    mesh.attributes.typed_maps.insert(
        name.into(),
        TypedMap {
            kind: "weight1".into(),
            dimension: 1,
            zero_default: true,
            points,
            corners: Vec::new(),
        },
    );
}

pub(crate) fn entries() -> Vec<Arc<dyn OpDef>> {
    vec![Arc::new(Typed::<StrandGrowOp>::new(
        ID,
        "Grow Strands",
        "Curves",
        true,
        vec![
            count("count", "Strands", 1, MOST_STRANDS),
            distance("length", "Length"),
            Field::new("lengthRandom", "Length Random", FieldKind::Percent),
            count("segments", "Segments", 1, MOST_SEGMENTS),
            Field::new("lean", "Lean", FieldKind::Percent),
            distance("curlRadius", "Curl Radius"),
            Field::new("curlTurns", "Curl Turns", FieldKind::Number),
            Field::new("densityMap", "Density Map", FieldKind::Text),
            count("guideEvery", "Guide Every", 0, 10_000),
            count("clumps", "Clumps", 0, MOST_STRANDS),
            Field::new("clump", "Clump", FieldKind::Percent),
            distance("frizz", "Frizz"),
            count("seed", "Seed", 0, 100_000),
            check("keepSurface", "Keep Surface"),
            check("pinRoots", "Pin Roots"),
        ],
    ))]
}
