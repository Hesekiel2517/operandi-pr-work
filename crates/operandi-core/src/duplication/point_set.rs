//! Point sets: what every point source hands an Instancer (Replicators
//! 2.0). A mesh's points, a Surface or Curve Generator's points, point
//! operators (Push Apart) and, later, particle caches
//! (physics stage 5, Dynamic Replicator) all speak this one format, so they
//! chain: source → operators → Instancer.
//!
//! One row per point, as columns: a stable id (operators and overrides key
//! on it, never on the row), position, orientation, scale and velocity.
//! Each point's transform is position · orientation · scale, the same
//! composition as an item's (`Transform::matrix`), so a cloud's copies
//! land exactly where they did before point sets.
//!
//! Point stream (Particles & Replicator concept, step 1, provisional):
//! besides those columns a set carries any number of **named
//! attributes** ([`attr`] names the shared ones). A cloud's vertex maps
//! other than the Replica maps come in as attributes under their own
//! names, point operators read and write them by name, and the Instancer
//! reads `visible`, `time_offset`, `time_scale` and `color` per copy
//! (instance_set.rs). The Replica Member values stay their own column
//! (`variant`), as before.
use crate::{Mesh, Scene};
use glam::{DMat4, DQuat, DVec3};
use std::collections::BTreeMap;

/// The shared attribute names of the point stream. A physics rule, a point
/// operator and the Instancer mean the same value by the same name.
pub mod attr {
    /// Stable instance id (the `ids` column).
    pub const ID: &str = "id";
    /// Position (the `positions` column).
    pub const POSITION: &str = "position";
    /// Rotation (the `orientations` column; XYZ angles in radians when
    /// read or written as a vector).
    pub const ROTATION: &str = "rotation";
    /// Scale (the `scales` column).
    pub const SCALE: &str = "scale";
    /// Which variant a point shows (the Replica Member column).
    pub const VARIANT: &str = "variant";
    /// Seconds subtracted from the copy's time (added to the Instancer's
    /// Time Offset).
    pub const TIME_OFFSET: &str = "time_offset";
    /// Playback speed factor (1 = as set on the Instancer).
    pub const TIME_SCALE: &str = "time_scale";
    /// Below 0.5 the point makes no copy.
    pub const VISIBLE: &str = "visible";
    /// A colour per point (linear RGB, 0..1).
    pub const COLOR: &str = "color";
    /// A number 0..1 per point from its id and a seed.
    pub const RANDOM: &str = "random";
    /// Seconds since a particle was born.
    pub const AGE: &str = "age";
    /// Metres per second (the `velocities` column).
    pub const VELOCITY: &str = "velocity";
    /// Names that are columns of their own, never entries of
    /// `PointSet::attributes`.
    pub const BUILT_IN: [&str; 6] = [ID, POSITION, ROTATION, SCALE, VARIANT, VELOCITY];
}

/// One named attribute: a number or a vector per point.
#[derive(Clone, Debug, PartialEq)]
pub enum Column {
    Number(Vec<f64>),
    Vector(Vec<DVec3>),
}

impl Column {
    pub fn len(&self) -> usize {
        match self {
            Column::Number(v) => v.len(),
            Column::Vector(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Point `i`'s value as a number (a vector's X).
    pub fn number(&self, i: usize) -> Option<f64> {
        match self {
            Column::Number(v) => v.get(i).copied(),
            Column::Vector(v) => v.get(i).map(|v| v.x),
        }
    }

    /// Point `i`'s value as a vector (a number in all three).
    pub fn vector(&self, i: usize) -> Option<DVec3> {
        match self {
            Column::Number(v) => v.get(i).map(|&x| DVec3::splat(x)),
            Column::Vector(v) => v.get(i).copied(),
        }
    }

    /// Values per point (1 or 3).
    pub fn width(&self) -> usize {
        match self {
            Column::Number(_) => 1,
            Column::Vector(_) => 3,
        }
    }

    fn pick(&self, keep: &impl Fn(&usize) -> bool) -> Column {
        fn pick<T: Copy>(v: &[T], keep: &impl Fn(&usize) -> bool) -> Vec<T> {
            (0..v.len()).filter(keep).map(|i| v[i]).collect()
        }
        match self {
            Column::Number(v) => Column::Number(pick(v, keep)),
            Column::Vector(v) => Column::Vector(pick(v, keep)),
        }
    }

    pub(crate) fn hash_into(&self, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        match self {
            Column::Number(v) => v.iter().for_each(|x| x.to_bits().hash(h)),
            Column::Vector(v) => v
                .iter()
                .for_each(|x| [x.x, x.y, x.z].iter().for_each(|c| c.to_bits().hash(h))),
        }
    }
}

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
    /// Optional Replica Member map values, carried through point operators.
    pub(crate) member_rows: Vec<Option<usize>>,
    /// The surface normal at each point (a Surface Generator's), for
    /// operators that keep points on their surface. Empty when unknown.
    pub normals: Vec<DVec3>,
    /// The curve direction at each point (a Curve Generator's), for
    /// operators that keep points on their curve. Empty when unknown.
    pub tangents: Vec<DVec3>,
    /// Named attributes ([`attr`]), each one value per point.
    pub attributes: BTreeMap<String, Column>,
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

    /// The set without the points `drop` marks (every column kept in
    /// step).
    pub fn without(&self, drop: &[bool]) -> PointSet {
        let keep = |i: &usize| !drop.get(*i).copied().unwrap_or(false);
        fn pick<T: Copy>(v: &[T], keep: &impl Fn(&usize) -> bool) -> Vec<T> {
            (0..v.len()).filter(keep).map(|i| v[i]).collect()
        }
        PointSet {
            world: self.world,
            ids: pick(&self.ids, &keep),
            positions: pick(&self.positions, &keep),
            orientations: pick(&self.orientations, &keep),
            scales: pick(&self.scales, &keep),
            velocities: pick(&self.velocities, &keep),
            member_rows: pick(&self.member_rows, &keep),
            normals: pick(&self.normals, &keep),
            tangents: pick(&self.tangents, &keep),
            attributes: (self.attributes.iter())
                .map(|(name, c)| (name.clone(), c.pick(&keep)))
                .collect(),
        }
    }

    /// Point `i`'s number attribute `name` (`variant` reads the Replica
    /// Member column), when the set has it.
    pub fn number(&self, name: &str, i: usize) -> Option<f64> {
        if name == attr::VARIANT {
            return self.member_rows.get(i).copied().flatten().map(|r| r as f64);
        }
        self.attributes.get(name)?.number(i)
    }

    /// Point `i`'s vector attribute `name`, when the set has it.
    pub fn vector(&self, name: &str, i: usize) -> Option<DVec3> {
        self.attributes.get(name)?.vector(i)
    }

    /// Sets point `i`'s number attribute `name`, adding the column (every
    /// other point `fill`) when the set has none. `variant` writes the
    /// Replica Member column (a negative value clears it).
    pub fn set_number(&mut self, name: &str, i: usize, value: f64, fill: f64) {
        let n = self.len();
        if name == attr::VARIANT {
            if self.member_rows.len() != n {
                self.member_rows.resize(n, None);
            }
            if let Some(row) = self.member_rows.get_mut(i) {
                *row = (value >= 0. && value.is_finite()).then(|| value.round() as usize);
            }
            return;
        }
        let column = self
            .attributes
            .entry(name.to_string())
            .or_insert_with(|| Column::Number(vec![fill; n]));
        match column {
            Column::Number(v) => {
                v.resize(n, fill);
                v[i] = value;
            }
            Column::Vector(v) => {
                v.resize(n, DVec3::splat(fill));
                v[i] = DVec3::splat(value);
            }
        }
    }

    /// Sets point `i`'s vector attribute `name`, adding the column (every
    /// other point `fill`) when the set has none.
    pub fn set_vector(&mut self, name: &str, i: usize, value: DVec3, fill: DVec3) {
        let n = self.len();
        let column = self
            .attributes
            .entry(name.to_string())
            .or_insert_with(|| Column::Vector(vec![fill; n]));
        if let Column::Number(v) = column {
            *column = Column::Vector(v.iter().map(|&x| DVec3::splat(x)).collect());
        }
        if let Column::Vector(v) = column {
            v.resize(n, fill);
            v[i] = value;
        }
    }

    /// Adds a point at rest.
    pub fn push(&mut self, id: u64, position: DVec3, orientation: DQuat, scale: DVec3) {
        self.ids.push(id);
        self.positions.push(position);
        self.orientations.push(orientation);
        self.scales.push(scale);
        for column in self.attributes.values_mut() {
            match column {
                Column::Number(v) => v.push(0.),
                Column::Vector(v) => v.push(DVec3::ZERO),
            }
        }
    }
}

/// A mesh's points as a set (in the mesh's own space; `world` is left at
/// identity): ids from [`crate::replicator::point_ids`], rotation and scale
/// from the Replica Rotation / Replica Scale maps when the mesh has them.
pub fn from_cloud(mesh: &Mesh) -> PointSet {
    cloud_points(mesh, mesh.vertices.len())
}

fn cloud_points(mesh: &Mesh, limit: usize) -> PointSet {
    let maps = &mesh.attributes.typed_maps;
    let read = |name: &str, v: usize| -> Option<DVec3> {
        let x = maps.get(name)?.points.get(&(v as u32))?;
        (x.len() == 3).then(|| DVec3::new(x[0], x[1], x[2]))
    };
    let mut set = PointSet {
        world: DMat4::IDENTITY,
        ..Default::default()
    };
    for (v, id) in crate::replicator::point_ids(mesh)
        .into_iter()
        .take(limit)
        .enumerate()
    {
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
    if let Some(members) = maps.get(crate::replicator::MEMBER_MAP) {
        set.member_rows = (0..set.len())
            .map(|v| {
                members
                    .points
                    .get(&(v as u32))?
                    .first()
                    .map(|&row| row.max(0.) as usize)
            })
            .collect();
    }
    read_attributes(mesh, &mut set);
    set
}

/// The Replica maps: columns of their own, never attributes.
const REPLICA_MAPS: [&str; 4] = [
    crate::replicator::ROTATION_MAP,
    crate::replicator::SCALE_MAP,
    crate::replicator::MEMBER_MAP,
    crate::replicator::ID_MAP,
];

/// A cloud's other vertex maps with one or three values a point, as
/// attributes under their own names (a point without a value reads 0).
fn read_attributes(mesh: &Mesh, set: &mut PointSet) {
    let n = set.len();
    for (name, map) in &mesh.attributes.typed_maps {
        if REPLICA_MAPS.contains(&name.as_str()) || attr::BUILT_IN.contains(&name.as_str()) {
            continue;
        }
        let width = map.points.values().map(Vec::len).max().unwrap_or(0);
        let column = match width {
            1 => Column::Number(
                (0..n)
                    .map(|v| {
                        map.points
                            .get(&(v as u32))
                            .and_then(|x| x.first().copied())
                            .unwrap_or(0.)
                    })
                    .collect(),
            ),
            3 => Column::Vector(
                (0..n)
                    .map(|v| {
                        map.points
                            .get(&(v as u32))
                            .filter(|x| x.len() == 3)
                            .map_or(DVec3::ZERO, |x| DVec3::new(x[0], x[1], x[2]))
                    })
                    .collect(),
            ),
            _ => continue,
        };
        set.attributes.insert(name.clone(), column);
    }
}

/// Up to `limit` points of item `source`: a generator's, a Push Apart's,
/// or a mesh item's own points. `None` when it gives none (gone, or
/// neither).
pub fn of_item(scene: &Scene, source: u64, limit: usize) -> Option<PointSet> {
    let item = scene.item(source)?;
    if item.generator.is_some() {
        return super::generator::generated(scene, source, limit);
    }
    if item.push_apart.is_some() {
        return super::push_apart::pushed(scene, source, limit);
    }
    if item.point_op.is_some() {
        return super::point_op::operated(scene, source, limit);
    }
    if !item.is_mesh() {
        return None;
    }
    let mut set = cloud_points(&item.mesh, limit);
    set.world = scene.world_matrix(source).ok()?;
    Some(set)
}

impl crate::Item {
    /// Whether this item makes points for an Instancer without being a
    /// mesh: a generator or a point operator (Push Apart, point_op.rs).
    pub fn makes_points(&self) -> bool {
        self.generator.is_some() || self.push_apart.is_some() || self.point_op.is_some()
    }
}

/// The item at the root of `source`'s chain of point operators (itself
/// when it is no operator); `None` for a loop or a gone item.
fn root(scene: &Scene, source: u64) -> Option<&crate::Item> {
    let mut at = source;
    for _ in 0..=scene.items.len() {
        let item = scene.item(at)?;
        match (item.push_apart.as_deref(), item.point_op.as_deref()) {
            (Some(p), _) => at = p.input,
            (None, Some(op)) => at = op.input,
            (None, None) => return Some(item),
        }
    }
    None
}

/// The item whose space `source`'s points are in (`PointSet::world`): a
/// mesh itself, a generator's source mesh, an operator's input's.
pub(crate) fn origin(scene: &Scene, source: u64) -> Option<u64> {
    let item = root(scene, source)?;
    Some(item.generator.as_ref().map_or(item.id, |g| {
        if g.kind == super::generator::GeneratorKind::Array {
            item.id
        } else {
            g.source
        }
    }))
}

/// Whether item `source`'s points carry stable instance ids: a generator's
/// (from what made them), a mesh's [`crate::replicator::ID_MAP`], or an
/// operator passing either on.
pub fn stable_ids(scene: &Scene, source: u64) -> bool {
    root(scene, source).is_some_and(|i| {
        i.generator.is_some()
            || i.mesh
                .attributes
                .typed_maps
                .contains_key(crate::replicator::ID_MAP)
    })
}

/// How many points item `source` makes before the copy limit (an
/// operator's count is its input's, before it drops any).
pub fn count_of(scene: &Scene, source: u64) -> usize {
    match root(scene, source) {
        Some(i) if i.generator.is_some() => super::generator::generated_count(scene, i.id)
            .try_into()
            .unwrap_or(usize::MAX),
        Some(i) if i.is_mesh() => i.mesh.read().as_read().point_count(),
        _ => 0,
    }
}
