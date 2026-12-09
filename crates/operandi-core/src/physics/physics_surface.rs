//! Particle Surface (physics stage 11, core side): a mesh item that shows
//! a closed, smooth surface around another item's particles at every
//! frame, so a liquid, a sand pile or a particle system renders, exports
//! and freezes like any mesh.
//!
//! The item's settings (`PhysicsData::ParticleSurface`) name the source:
//! a Particles item or a material body (sand, snow, soil, liquid). Where
//! the source is simulated at the shown frame, its particles are used
//! (before the start there are none, so the surface is empty). A plain
//! mesh as the source gives its own points, so a point cloud can be
//! meshed as well. The
//! shown scene (`meshops/evaluate.rs`) replaces the item's own mesh with
//! the surface (physics_surface_mesh.rs); the document keeps its own mesh
//! (empty when it was added), so the surface is never saved per frame,
//! only Freeze writes it in.
//!
//! Scene data only, like `physics_continua.rs`. Every name, default and
//! range here is Operandi's own and *provisional* (PHYS-Q22 in
//! docs/SPECIFICATION_QUESTIONS.md).
use std::hash::Hasher;
use std::sync::{Arc, Mutex};

use glam::{DMat4, DVec3};
use serde::{Deserialize, Serialize};

use crate::fxhash::{FxHashMap, FxHasher};
use crate::physics::physics_surface_mesh::{SurfaceMesh, SurfaceParams, mesh_particles};
use crate::physics_items::PhysicsData;
use crate::scene::{Item, Scene};
use crate::{Face, Mesh, Result};

/// A new surface's name, after its source's: "<source> Surface".
pub const SURFACE_SUFFIX: &str = "Surface";
/// The reach a new surface starts with (× the radius): twice the radius
/// joins particles up to a radius apart into one sheet.
pub const DEFAULT_REACH: f64 = 2.0;
/// Smoothing passes a new surface starts with.
pub const DEFAULT_SMOOTHING: u32 = 4;
/// A new surface's voxel, as a share of its radius: two voxels per
/// radius keep a lone particle round.
pub const VOXEL_PER_RADIUS: f64 = 0.5;
/// A liquid's particle radius as a share of its Resolution: FLIP seeds
/// 2×2×2 particles per voxel, so they sit half a voxel apart; a little
/// more than that closes the gaps between them.
pub const RADIUS_PER_RESOLUTION: f64 = 0.6;
/// Metres, the smallest and largest radius and voxel size.
pub const SIZE_RANGE: (f64, f64) = (1.0e-4, 100.0);
pub const REACH_RANGE: (f64, f64) = (1.0, 8.0);
pub const SMOOTHING_LIMIT: u32 = 50;
/// Surfaces whose meshes are kept for the next frame drawn (the cache).
const CACHE_ITEMS: usize = 32;

/// A Particle Surface's settings (`PhysicsData::ParticleSurface` on a
/// mesh item). SI units.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ParticleSurface {
    /// The item whose particles (or points) it wraps.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<u64>,
    /// Switched off: the item shows its own mesh.
    pub enabled: bool,
    /// Metres: a lone particle's radius (× its size when Use Particle Size).
    pub radius: f64,
    /// Metres: the grid spacing. Smaller is finer and slower.
    pub voxel_size: f64,
    /// How far a particle reaches, × its radius.
    pub reach: f64,
    /// Smoothing passes.
    pub smoothing: u32,
    /// Particles' own sizes scale their radius.
    pub use_sizes: bool,
    /// The polygons' material.
    pub material: String,
}

impl Default for ParticleSurface {
    fn default() -> Self {
        let radius = 0.05;
        Self {
            source: None,
            enabled: true,
            radius,
            voxel_size: radius * VOXEL_PER_RADIUS,
            reach: DEFAULT_REACH,
            smoothing: DEFAULT_SMOOTHING,
            use_sizes: true,
            material: crate::material::DEFAULT_MATERIAL.into(),
        }
    }
}

impl ParticleSurface {
    /// A surface for `source`, sized to its particles.
    pub fn for_source(source: &Item) -> Self {
        let radius = match (source.particles(), source.continuum()) {
            (Some(p), _) => p.radius,
            (None, Some(c)) => c.resolution * RADIUS_PER_RESOLUTION,
            _ => Self::default().radius,
        };
        Self {
            source: Some(source.id),
            radius,
            voxel_size: radius * VOXEL_PER_RADIUS,
            material: most_used_material(&source.mesh),
            ..Self::default()
        }
    }
    fn params(&self) -> SurfaceParams {
        SurfaceParams {
            radius: self.radius,
            voxel_size: self.voxel_size,
            reach: self.reach,
            smoothing: self.smoothing,
        }
    }
}

fn most_used_material(mesh: &Mesh) -> String {
    let mut count: FxHashMap<&str, usize> = FxHashMap::default();
    for f in mesh.faces.iter() {
        *count.entry(f.material.as_str()).or_default() += 1;
    }
    count
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0)))
        .map(|(m, _)| m.to_owned())
        .unwrap_or_else(|| crate::material::DEFAULT_MATERIAL.into())
}

/// One edit of a surface's settings.
#[derive(Clone, Debug, PartialEq)]
pub enum SurfaceEdit {
    Source(u64),
    Enabled(bool),
    Radius(f64),
    VoxelSize(f64),
    Reach(f64),
    Smoothing(u32),
    UseSizes(bool),
    Material(String),
}

fn between(name: &str, v: f64, (lo, hi): (f64, f64)) -> Result<()> {
    if v.is_finite() && (lo..=hi).contains(&v) {
        Ok(())
    } else {
        Err(format!("{name} must be between {lo} and {hi}"))
    }
}

impl SurfaceEdit {
    /// The undo step's name.
    pub fn label(&self) -> &'static str {
        match self {
            SurfaceEdit::Source(_) => "Surface Source",
            SurfaceEdit::Enabled(_) => "Enable Surface",
            SurfaceEdit::Radius(_) => "Particle Radius",
            SurfaceEdit::VoxelSize(_) => "Voxel Size",
            SurfaceEdit::Reach(_) => "Reach",
            SurfaceEdit::Smoothing(_) => "Smoothing",
            SurfaceEdit::UseSizes(_) => "Use Particle Size",
            SurfaceEdit::Material(_) => "Surface Material",
        }
    }
    /// Refuses a value out of range, with what is allowed.
    pub fn check(&self) -> Result<()> {
        match self {
            SurfaceEdit::Radius(v) => between("Particle Radius", *v, SIZE_RANGE),
            SurfaceEdit::VoxelSize(v) => between("Voxel Size", *v, SIZE_RANGE),
            SurfaceEdit::Reach(v) => between("Reach", *v, REACH_RANGE),
            SurfaceEdit::Smoothing(v) if *v > SMOOTHING_LIMIT => {
                Err(format!("Smoothing must be at most {SMOOTHING_LIMIT}"))
            }
            SurfaceEdit::Material(m) if m.trim().is_empty() => {
                Err("The material needs a name".into())
            }
            _ => Ok(()),
        }
    }
    pub fn apply(&self, s: &mut ParticleSurface) {
        match self {
            SurfaceEdit::Source(v) => s.source = Some(*v),
            SurfaceEdit::Enabled(v) => s.enabled = *v,
            SurfaceEdit::Radius(v) => s.radius = *v,
            SurfaceEdit::VoxelSize(v) => s.voxel_size = *v,
            SurfaceEdit::Reach(v) => s.reach = *v,
            SurfaceEdit::Smoothing(v) => s.smoothing = *v,
            SurfaceEdit::UseSizes(v) => s.use_sizes = *v,
            SurfaceEdit::Material(v) => s.material = v.trim().to_owned(),
        }
    }
}

impl Item {
    /// Its surface settings, when it is a Particle Surface (a mesh item).
    pub fn particle_surface(&self) -> Option<&ParticleSurface> {
        if !self.is_mesh() {
            return None;
        }
        match self.common.physics.as_deref() {
            Some(PhysicsData::ParticleSurface(s)) => Some(s),
            _ => None,
        }
    }
    pub fn particle_surface_mut(&mut self) -> Option<&mut ParticleSurface> {
        if !self.is_mesh() {
            return None;
        }
        match self.common.physics.as_deref_mut() {
            Some(PhysicsData::ParticleSurface(s)) => Some(s),
            _ => None,
        }
    }
    pub fn is_particle_surface(&self) -> bool {
        self.particle_surface().is_some()
    }
    /// Whether a Particle Surface can wrap it: anything with points.
    pub fn can_be_surface_source(&self) -> bool {
        self.is_mesh() && !self.is_particle_surface()
    }
}

impl Scene {
    /// The Particle Surfaces, in item order.
    pub fn particle_surfaces(&self) -> impl Iterator<Item = &Item> {
        self.items.iter().filter(|i| i.is_particle_surface())
    }

    /// Adds a Particle Surface wrapping `source`, at the origin, named
    /// after it. The selection is left alone.
    pub fn add_particle_surface(&mut self, source: u64) -> Result<u64> {
        let src = self.item(source).ok_or("There is no source item")?;
        let settings = ParticleSurface::for_source(src);
        let name = self.free_name(&format!("{} {SURFACE_SUFFIX}", src.name));
        self.new_mesh_named(Some(name))?;
        let item = self.items.last_mut().expect("just added");
        item.common.physics = Some(Box::new(PhysicsData::ParticleSurface(settings)));
        Ok(item.id)
    }

    /// The source's particles in world space and their sizes (empty when
    /// they don't scale): the simulated ones when shown, else its points.
    fn surface_points(&self, s: &ParticleSurface) -> Option<(Vec<DVec3>, Vec<f64>)> {
        let id = s.source?;
        if let Some(shown) = self.particle_points.get(id) {
            let sizes = if s.use_sizes {
                shown.data.sizes.clone()
            } else {
                Vec::new()
            };
            return Some((shown.data.positions.clone(), sizes));
        }
        let item = self.item(id)?;
        // A simulated item away from its simulated frames has no particles
        // (its own mesh is only where they start).
        if item.shows_simulated_points() {
            return Some((Vec::new(), Vec::new()));
        }
        let world = self.world_matrix(id).ok()?;
        let points = item
            .mesh
            .vertices
            .iter()
            .map(|p| world.transform_point3(*p));
        Some((points.collect(), Vec::new()))
    }

    /// The surface item `id` shows now, in its own space; `None` when it
    /// isn't an enabled surface with a source.
    pub fn particle_surface_mesh(&self, id: u64) -> Option<Result<Mesh>> {
        let item = self.item(id)?;
        let s = item.particle_surface().filter(|s| s.enabled)?;
        let (points, sizes) = self.surface_points(s)?;
        let world = match self.world_matrix(id) {
            Ok(w) => w,
            Err(e) => return Some(Err(e)),
        };
        Some(cached_surface(id, &points, &sizes, s).and_then(|m| surface_to_mesh(&m, world, s)))
    }
}

/// The scene with every Particle Surface showing its surface; `None` when
/// the scene has none (`meshops/evaluate.rs`). A surface that can't be
/// built (Voxel Size too fine) keeps its own mesh.
pub fn with_particle_surfaces(scene: &Scene) -> Option<Scene> {
    let ids: Vec<u64> = scene.particle_surfaces().map(|i| i.id).collect();
    let built: Vec<(u64, Mesh)> = ids
        .into_iter()
        .filter_map(|id| Some((id, scene.particle_surface_mesh(id)?.ok()?)))
        .collect();
    if built.is_empty() {
        return None;
    }
    let mut out = scene.clone();
    for (id, mesh) in built {
        if let Some(item) = out.item_mut(id) {
            item.mesh = mesh.into();
        }
    }
    Some(out)
}

/// The finished surface in the item's space (`world` is its world matrix).
fn surface_to_mesh(m: &SurfaceMesh, world: DMat4, s: &ParticleSurface) -> Result<Mesh> {
    if let Some(why) = crate::mesh::mesh_too_big(m.points.len(), m.quads.len()) {
        return Err(why);
    }
    let local = world.inverse();
    let faces: Vec<Face> = m
        .quads
        .iter()
        .map(|q| Face {
            vertices: q.to_vec(),
            uv: None,
            material: s.material.clone(),
            smooth: true,
            part: None,
            material_label: None,
        })
        .collect();
    Ok(Mesh {
        attributes: Default::default(),
        vertices: m
            .points
            .iter()
            .map(|p| local.transform_point3(*p))
            .collect(),
        faces: faces.into(),
        uv_maps: Default::default(),
    })
}

/// The last surface built per item, by what it was built from: drawing
/// the same frame again (every redraw, every scene copy) reuses it.
type SurfaceCache = FxHashMap<u64, (u64, Arc<SurfaceMesh>)>;
static CACHE: Mutex<Option<SurfaceCache>> = Mutex::new(None);

fn cached_surface(
    id: u64,
    points: &[DVec3],
    sizes: &[f64],
    s: &ParticleSurface,
) -> Result<Arc<SurfaceMesh>> {
    let key = input_key(points, sizes, &s.params());
    if let Some((k, m)) = CACHE
        .lock()
        .ok()
        .and_then(|c| c.as_ref()?.get(&id).cloned())
        && k == key
    {
        return Ok(m);
    }
    let mesh = Arc::new(mesh_particles(points, sizes, &s.params())?);
    if let Ok(mut cache) = CACHE.lock() {
        let cache = cache.get_or_insert_with(FxHashMap::default);
        if cache.len() >= CACHE_ITEMS && !cache.contains_key(&id) {
            cache.clear();
        }
        cache.insert(id, (key, mesh.clone()));
    }
    Ok(mesh)
}

/// A hash of everything the surface is built from.
fn input_key(points: &[DVec3], sizes: &[f64], p: &SurfaceParams) -> u64 {
    let mut h = FxHasher::default();
    h.write_usize(points.len());
    for q in points {
        for c in q.to_array() {
            h.write_u64(c.to_bits());
        }
    }
    h.write_usize(sizes.len());
    for s in sizes {
        h.write_u64(s.to_bits());
    }
    for v in [p.radius, p.voxel_size, p.reach] {
        h.write_u64(v.to_bits());
    }
    h.write_u32(p.smoothing);
    h.finish()
}
