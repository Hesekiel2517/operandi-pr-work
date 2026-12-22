//! Center and Pivot selection frames (CP-10..51).
use super::item_shear::own_axes;
use crate::rigging::rig::Pivot;
use crate::{Mode, Result, Scene};
use glam::{DMat3, DMat4, DQuat, DVec3, EulerRot};

pub(crate) fn parent_world(scene: &Scene, id: u64) -> Result<DMat4> {
    scene
        .item(id)
        .ok_or("Missing item")?
        .parent
        .map_or(Ok(DMat4::IDENTITY), |parent| scene.world_matrix(parent))
}

pub(crate) fn validate_targets(scene: &Scene, ids: &[u64]) -> Result<()> {
    scene.refuse_locked(ids)?;
    if ids.iter().any(|&id| {
        scene
            .item(id)
            .is_some_and(|item| item.environment.is_some())
    }) {
        return Err(crate::environment::NO_TRANSFORM.into());
    }
    Ok(())
}

// Channel decomposition can add roundoff to an unchanged affine frame.
const FRAME_EPSILON: f64 = 1e-12;

fn inverse(matrix: DMat4) -> Result<DMat4> {
    let inverse = matrix.inverse();
    if !inverse.is_finite() {
        return Err("The item or its parent has a flat transform".into());
    }
    Ok(inverse)
}

/// Evaluated origin or pivot, with its world orientation.
pub(crate) fn frame(scene: &Scene, id: u64, mode: Mode) -> Result<DMat4> {
    if mode == Mode::Pivot {
        let rotation = own_axes(parent_world(scene, id)?) * scene.item_pivot_offset(id).1;
        return Ok(crate::item_shear::placed(rotation, scene.item_pivot(id)?));
    }
    let world = scene.world_matrix(id)?;
    Ok(crate::item_shear::placed(
        own_axes(world),
        world.w_axis.truncate(),
    ))
}

/// Solve for the channels with the pivot factored out. Compensation can
/// adjust a locked child's stored channels because its world pose stays put.
fn write_world(scene: &mut Scene, id: u64, world: DMat4, pivot: Pivot) -> Result<()> {
    let local = inverse(parent_world(scene, id)?)? * world;
    let axes = DMat3::from_quat(rotation(pivot.rotation));
    let translation = local.transform_point3(pivot.position) - pivot.position;
    let linear = axes.transpose() * DMat3::from_mat4(local) * axes;
    let channels = crate::item_shear::placed(linear, translation);
    let item = scene.item_mut(id).ok_or("Missing item")?;
    let mut next = item.transform.clone();
    next.translation = translation;
    if linear.abs_diff_eq(DMat3::from_mat4(next.matrix()), FRAME_EPSILON) && channels.is_finite() {
        item.transform = next;
        return Ok(());
    }
    item.transform = crate::item_shear::from_matrix(channels, &next)
        .ok_or("The item cannot hold this transform")?;
    Ok(())
}

pub(crate) fn write_item_world(scene: &mut Scene, id: u64, world: DMat4) -> Result<()> {
    write_world(scene, id, world, stored_pivot(scene, id))
}

fn stored_pivot(scene: &Scene, id: u64) -> Pivot {
    scene
        .animation
        .rig
        .pivots
        .get(&id)
        .copied()
        .unwrap_or_default()
}

/// Center edits rebase positions and direction maps in the mesh, plus the
/// local transforms of direct children. Descendants inherit the compensation.
pub(crate) fn set_center(scene: &mut Scene, id: u64, world: DMat4) -> Result<()> {
    let old = scene.world_matrix(id)?;
    if old.abs_diff_eq(world, FRAME_EPSILON) {
        return Ok(());
    }
    let item = scene.item(id).ok_or("Missing item")?;
    if item.is_mesh()
        && (item.instance_of.is_some()
            || item.mesh_stack.is_some()
            || item.multires.is_some()
            || item.mesh.attributes.solid_sketch.is_some()
            || scene
                .items
                .iter()
                .any(|other| other.instance_of == Some(id)))
    {
        return Err("Center editing needs an independent base mesh".into());
    }
    let children = scene
        .items
        .iter()
        .filter(|child| child.parent == Some(id))
        .map(|child| Ok((child.id, scene.world_matrix(child.id)?)))
        .collect::<Result<Vec<_>>>()?;
    let fixed_pivot = scene
        .animation
        .rig
        .pivots
        .contains_key(&id)
        .then(|| frame(scene, id, Mode::Pivot))
        .transpose()?;
    write_item_world(scene, id, world)?;
    if let Some(pivot) = fixed_pivot {
        set_pivot(scene, id, pivot)?;
    }
    let actual = scene.world_matrix(id)?;
    let item = scene.item_mut(id).ok_or("Missing item")?;
    if item.is_mesh() {
        let rebase = inverse(actual)? * old;
        item.mesh = crate::item_transform_ops::bake_mesh(&item.mesh, rebase).into();
    }
    for (child, world) in children {
        write_world(scene, child, world, stored_pivot(scene, child))?;
    }
    Ok(())
}

/// Changing a pivot preserves the evaluated local matrix, including the
/// origin. Solve for its parent-space offset against that same matrix.
pub(crate) fn set_pivot(scene: &mut Scene, id: u64, desired: DMat4) -> Result<()> {
    if frame(scene, id, Mode::Pivot)?.abs_diff_eq(desired, FRAME_EPSILON) {
        return Ok(());
    }
    let world = scene.world_matrix(id)?;
    let parent = own_axes(parent_world(scene, id)?);
    let local = parent.transpose() * DMat3::from_mat4(desired);
    let (x, y, z) = local.to_euler(EulerRot::XYZ);
    let stored = Pivot {
        position: inverse(world)?.transform_point3(desired.w_axis.truncate()),
        rotation: DVec3::new(x, y, z),
    };
    write_world(scene, id, world, stored)?;
    if stored == Pivot::default() {
        scene.animation.rig.pivots.remove(&id);
    } else {
        scene.animation.rig.pivots.insert(id, stored);
    }
    Ok(())
}

pub(crate) fn rotation(angles: DVec3) -> DQuat {
    DQuat::from_euler(EulerRot::XYZ, angles.x, angles.y, angles.z)
}

impl Scene {
    /// An in-place copy keeps the pivot that contributes to its center and
    /// geometry placement, under the copy's own item ID.
    pub(crate) fn copy_item_pivot(&mut self, source: u64, copy: u64) {
        if let Some(pivot) = self.animation.rig.pivots.get(&source).copied() {
            self.animation.rig.pivots.insert(copy, pivot);
        }
    }

    /// The world position and axes of an item's center or pivot.
    pub fn item_frame(&self, id: u64, mode: Mode) -> Result<DMat4> {
        frame(self, id, mode)
    }
}

impl crate::Editor {
    /// The editable preview rebases the mesh and the inverse item placement
    /// together. The viewport can keep using the already cached geometry
    /// while both changes cancel in world space.
    pub(crate) fn unchanged_frame_edit_display(&self) -> Option<&Scene> {
        let live = self.session.live.as_ref()?;
        let mode = live.base.selection.mode;
        if !mode.edits_item_frame() || !live.tool.transforms_items() {
            return None;
        }
        if mode == Mode::Pivot
            || live
                .base
                .selected_items()
                .iter()
                .all(|&id| live.base.item(id).is_some_and(|item| item.is_mesh()))
        {
            return Some(&live.base);
        }
        None
    }
}
