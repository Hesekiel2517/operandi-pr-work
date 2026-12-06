//! Surface Generator items (RP-Q3, provisional): points spread over a
//! mesh's polygons, for an Instancer's Point Source. Like the other point
//! producers to come (a Curve Generator, particle caches), it is its own
//! item; the Instancer only reads its points, so one generator can feed
//! several Instancers (and later particle emitters).
//!
//! Each polygon gets about `area / spacing²` points: the whole part always,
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
//!
//! The points sit on the Source mesh's base mesh (not its Mesh Stack) and
//! move with that mesh; the generator item's own transform doesn't move
//! them.
use super::point_set::PointSet;
use crate::{Mesh, Result, Scene, Transform};
use glam::{DMat4, DQuat, DVec3};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// The name of a new Surface Generator.
pub const SURFACE_GENERATOR_NAME: &str = "Surface Generator";
/// Spacing when a generator starts (metres).
pub const DEFAULT_SPACING: f64 = 0.1;
/// The smallest Spacing (metres); a 1 m² polygon then takes a million
/// points.
pub const MIN_SPACING: f64 = 0.001;

/// A Surface Generator's settings, shown in Properties.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SurfaceGenerator {
    /// The mesh item whose polygons the points spread over (0: none yet).
    pub source: u64,
    /// The average distance between points, metres.
    pub spacing: f64,
    /// Drives where each point lands.
    pub seed: u32,
    /// Each point's Y axis follows its polygon's normal (X along the
    /// polygon's first edge); off, points take the mesh's own axes.
    pub align_to_normal: bool,
}

impl Default for SurfaceGenerator {
    fn default() -> Self {
        Self {
            source: 0,
            spacing: DEFAULT_SPACING,
            seed: 401,
            align_to_normal: true,
        }
    }
}

impl SurfaceGenerator {
    pub fn validate(&self) -> Result<()> {
        if !(self.spacing.is_finite() && self.spacing >= MIN_SPACING) {
            return Err(format!("Spacing is at least {MIN_SPACING} m"));
        }
        Ok(())
    }
}

/// The source mesh item of generator `id`, when it has a usable one.
fn source_of(scene: &Scene, id: u64) -> Option<(&SurfaceGenerator, &crate::Item)> {
    let generator = scene.item(id)?.surface_generator.as_deref()?;
    let source = scene
        .item(generator.source)
        .filter(|s| s.id != id && s.is_mesh())?;
    Some((generator, source))
}

/// Up to `limit` points of generator item `id`; `None` when `id` isn't a
/// Surface Generator or it has no source mesh.
pub fn generated(scene: &Scene, id: u64, limit: usize) -> Option<PointSet> {
    let (generator, source) = source_of(scene, id)?;
    let mut set = surface_points(
        &source.mesh,
        generator.spacing,
        generator.seed,
        generator.align_to_normal,
        limit,
    );
    set.world = scene.world_matrix(source.id).ok()?;
    Some(set)
}

/// How many points generator item `id` makes (0 when it makes none).
pub fn generated_count(scene: &Scene, id: u64) -> u64 {
    source_of(scene, id).map_or(0, |(g, source)| {
        surface_count(&source.mesh, g.spacing, g.seed)
    })
}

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

/// Up to `limit` surface samples of `mesh`, in the mesh's own space
/// (`world` left at identity).
pub fn surface_points(
    mesh: &crate::MeshSlot,
    spacing: f64,
    seed: u32,
    align: bool,
    limit: usize,
) -> PointSet {
    let mut set = PointSet {
        world: DMat4::IDENTITY,
        ..Default::default()
    };
    if spacing.is_nan() || spacing <= 0. {
        return set;
    }
    let polys = cached(mesh);
    'polygons: for p in &polys.0 {
        let n = count(p, spacing, seed);
        let area = *p.cumulative.last().unwrap_or(&0.);
        let frame = if align {
            let z = p.tangent.cross(p.normal);
            DQuat::from_mat3(&glam::DMat3::from_cols(p.tangent, p.normal, z))
        } else {
            DQuat::IDENTITY
        };
        for i in 0..n {
            if set.len() >= limit {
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
            set.push(sample_id(p.face, i), point, frame, DVec3::ONE);
        }
    }
    set
}

/// Sample `i` of polygon `face`'s instance id: below 2^53 (ids are kept as
/// whole numbers in f64 maps elsewhere), the same for any Seed and Spacing.
fn sample_id(face: u32, i: u64) -> u64 {
    mix(0, face, i, 0x5EED) >> 11
}

// ---------------------------------------------------------- scene

impl Scene {
    /// Add Item > Particles > Surface Generator: a new generator at the end
    /// of the item list with no source yet (picked in Properties). The
    /// selection is left alone. Returns its id.
    pub fn add_surface_generator(&mut self) -> Result<u64> {
        if self.next_id >= u64::MAX - 1 || self.items.len() >= crate::MAX_SCENE_ITEMS {
            return Err("Scene item/identity budget exhausted".into());
        }
        let name = self.free_name(SURFACE_GENERATOR_NAME);
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(crate::Item::from(crate::ItemData {
            id,
            name,
            visible: true,
            transform: Transform::default(),
            mesh: Mesh::default().into(),
            parent: None,
            source_id: None,
            source_display_name: None,
            subdivision: None,
            backdrop: None,
            camera: None,
            light: None,
            texture: None,
            locator: None,
            falloff: None,
            environment: None,
            common: Default::default(),
            elements: Default::default(),
            hides_children: false,
            mesh_stack: None,
            kit: None,
            volume: None,
            splats: None,
            instance_of: None,
            replicator: None,
            multires: None,
            usd_origin: None,
            reference: None,
            surface_generator: Some(Box::default()),
        }));
        Ok(id)
    }
}

impl crate::Editor {
    /// A Surface Generator's settings (Properties), one undo step.
    pub(crate) fn set_surface_generator(
        &mut self,
        item: u64,
        settings: SurfaceGenerator,
    ) -> Result<()> {
        self.require_idle()?;
        settings.validate()?;
        if settings.source == item {
            return Err("A Surface Generator can't spread over itself".into());
        }
        if settings.source != 0
            && !self
                .scene
                .item(settings.source)
                .is_some_and(|s| s.is_mesh())
        {
            return Err("A Surface Generator's source is a mesh item".into());
        }
        let before = self.scene.clone();
        let mut scene = self.scene.clone();
        let target = scene
            .item_mut(item)
            .filter(|i| i.surface_generator.is_some())
            .ok_or("That item isn't a Surface Generator")?;
        if target.surface_generator.as_deref() == Some(&settings) {
            return Ok(());
        }
        target.surface_generator = Some(Box::new(settings));
        self.commit_replicator_edit(scene, before, "Surface Generator Settings")
    }
}
