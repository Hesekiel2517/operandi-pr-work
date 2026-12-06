//! Point sets: what every point source hands an Instancer (Replicators
//! 2.0). A mesh's points, a Surface Generator's points and, later, a
//! Curve Generator, point operators (Push Apart) and particle caches
//! (physics stage 5, Dynamic Replicator) all speak this one format, so they
//! chain: source → operators → Instancer.
//!
//! One row per point, as columns: a stable id (operators and overrides key
//! on it, never on the row), position, orientation, scale and velocity.
//! Each point's transform is position · orientation · scale, the same
//! composition as an item's (`Transform::matrix`), so a cloud's copies
//! land exactly where they did before point sets.
use crate::{Mesh, Scene};
use glam::{DMat4, DQuat, DVec3};

/// The points of one source.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PointSet {
    /// The space the points are in (the source's world matrix).
    pub world: DMat4,
    /// Each point's stable id.
    pub ids: Vec<u64>,
    pub positions: Vec<DVec3>,
    pub orientations: Vec<DQuat>,
    pub scales: Vec<DVec3>,
    /// Metres per second, in the set's space. Empty when the source gives
    /// none (every point at rest); otherwise one per point.
    pub velocities: Vec<DVec3>,
}

impl PointSet {
    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// Point `i`'s transform in the set's space.
    pub fn local(&self, i: usize) -> DMat4 {
        DMat4::from_scale_rotation_translation(
            self.scales[i],
            self.orientations[i],
            self.positions[i],
        )
    }

    /// Point `i`'s velocity (zero when the set has none).
    pub fn velocity(&self, i: usize) -> DVec3 {
        self.velocities.get(i).copied().unwrap_or(DVec3::ZERO)
    }

    /// Adds a point at rest.
    pub fn push(&mut self, id: u64, position: DVec3, orientation: DQuat, scale: DVec3) {
        self.ids.push(id);
        self.positions.push(position);
        self.orientations.push(orientation);
        self.scales.push(scale);
    }
}

/// A mesh's points as a set (in the mesh's own space; `world` is left at
/// identity): ids from [`crate::replicator::point_ids`], rotation and scale
/// from the Replica Rotation / Replica Scale maps when the mesh has them.
pub fn from_cloud(mesh: &Mesh) -> PointSet {
    let maps = &mesh.attributes.typed_maps;
    let read = |name: &str, v: usize| -> Option<DVec3> {
        let x = maps.get(name)?.points.get(&(v as u32))?;
        (x.len() == 3).then(|| DVec3::new(x[0], x[1], x[2]))
    };
    let mut set = PointSet {
        world: DMat4::IDENTITY,
        ..Default::default()
    };
    for (v, id) in crate::replicator::point_ids(mesh).into_iter().enumerate() {
        let turn = crate::Transform {
            rotation: read(crate::replicator::ROTATION_MAP, v).unwrap_or(DVec3::ZERO),
            ..Default::default()
        };
        set.push(
            id,
            mesh.vertices[v],
            turn.rotation_quat(),
            read(crate::replicator::SCALE_MAP, v).unwrap_or(DVec3::ONE),
        );
    }
    set
}

/// Up to `limit` points of item `source`: a Surface Generator's, or a mesh
/// item's own points. `None` when it gives none (gone, or neither).
pub fn of_item(scene: &Scene, source: u64, limit: usize) -> Option<PointSet> {
    let item = scene.item(source)?;
    if item.surface_generator.is_some() {
        return super::surface_generator::generated(scene, source, limit);
    }
    if !item.is_mesh() {
        return None;
    }
    let mut set = from_cloud(&item.mesh);
    set.world = scene.world_matrix(source).ok()?;
    Some(set)
}
