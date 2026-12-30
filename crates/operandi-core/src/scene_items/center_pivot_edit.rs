//! One-shot Center and Pivot edits from Edit and Setup (CP-40..46).
use super::center_pivot::{
    CenterEdit, center_to_pivot, frame, inverse, parent_world, set_center, set_pivot,
    write_item_world,
};
use crate::item_shear::own_axes;
use crate::{Command, Editor, Mode, Result, RotationOrder, Scene};
use glam::{DMat3, DMat4, DVec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Position,
    Rotation,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edit {
    Bounds {
        subject: Mode,
        side: usize,
    },
    CenterToPivot,
    Set {
        part: Part,
        local: bool,
        value: DVec3,
    },
}

pub const BOUNDS_SIDES: &[&str] = &["center", "top", "bottom", "left", "right", "front", "back"];

impl Edit {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Bounds {
                subject: Mode::Center,
                ..
            } => "Center to Bounding Box",
            Self::Bounds { .. } => "Pivot to Bounding Box",
            Self::CenterToPivot => "Center to Pivot",
            Self::Set {
                part: Part::Position,
                ..
            } => "Position",
            Self::Set {
                part: Part::Rotation,
                ..
            } => "Rotation",
        }
    }

    pub(crate) fn apply(self, scene: &mut Scene) -> Result<()> {
        let mut targets = scene.selected_items();
        if targets.is_empty() {
            return Err("Select an item".into());
        }
        let mode = scene.selection.mode;
        let subject = match self {
            Self::Bounds { subject, .. } => subject,
            Self::CenterToPivot if mode == Mode::Item => Mode::Center,
            Self::CenterToPivot => return Err("Switch to Item mode to use Center to Pivot".into()),
            Self::Set { .. } if mode.edits_item_frame() => mode,
            // In Vertices, Edges or Polygons mode too, the item (SET-08).
            Self::Set { .. } => Mode::Item,
        };
        if let Self::Set {
            part,
            local: true,
            value,
        } = self
            && subject == Mode::Item
        {
            return write_channels(scene, &targets, part, value);
        }
        if matches!(self, Self::Bounds { .. }) {
            targets.retain(|&id| {
                scene
                    .item(id)
                    .is_some_and(|item| item.is_mesh() && !item.mesh.vertices.is_empty())
            });
            if targets.is_empty() {
                return Err("Select a mesh with geometry".into());
            }
        }
        let changes = targets
            .iter()
            .map(|&id| {
                let start = frame(scene, id, subject)?;
                let (part, destination) = self.destination(scene, id, start)?;
                Ok((id, part, destination))
            })
            .collect::<Result<Vec<_>>>()?;
        if self != Self::CenterToPivot {
            return apply_changes(scene, subject, changes);
        }
        // An item with nothing to hold still just moves there (CP-24).
        let (meshes, others): (Vec<_>, Vec<_>) = changes
            .into_iter()
            .partition(|&(id, _, _)| scene.item(id).is_some_and(|item| item.is_mesh()));
        let mut meshes: Vec<u64> = meshes.into_iter().map(|(id, _, _)| id).collect();
        super::center_pivot::validate_targets(scene, &meshes)?;
        meshes.sort_by_key(|&id| (crate::item_transform_ops::depth(scene, id), id));
        let mut next = scene.clone();
        apply_changes(&mut next, subject, others)?;
        for id in meshes {
            center_to_pivot(&mut next, id)?;
        }
        *scene = next;
        Ok(())
    }

    fn destination(self, scene: &Scene, id: u64, start: DMat4) -> Result<(Part, DMat4)> {
        let mut destination = start;
        let part = match self {
            Self::Bounds { side, .. } => {
                destination.w_axis = bounds(scene, id, side)?.extend(1.);
                Part::Position
            }
            Self::CenterToPivot => {
                destination.w_axis = scene.item_pivot(id)?.extend(1.);
                Part::Position
            }
            Self::Set { part, local, value } => {
                if !value.is_finite() {
                    return Err("The values must be finite".into());
                }
                // Measured with ITS-22 and SET-05: X turns first. The angles
                // are stored in the item's or pivot's own order.
                let turn = DMat4::from_quat(RotationOrder::Xyz.quat(value));
                destination = match (part, local) {
                    (Part::Position, true) => {
                        DMat4::from_translation(from_center(scene, id, value)?)
                    }
                    (Part::Position, false) => DMat4::from_translation(value),
                    // SET-24: a pivot's turn is written, inside the parent.
                    (Part::Rotation, true) if scene.selection.mode == Mode::Pivot => {
                        DMat4::from_mat3(own_axes(parent_world(scene, id)?)) * turn
                    }
                    // SET-22: a center turns further inside the item.
                    (Part::Rotation, true) => start * turn,
                    (Part::Rotation, false) => turn,
                };
                part
            }
        };
        Ok((part, destination))
    }
}

/// The place `value` away from an item's center, along the item's own axes
/// and in its parent's units (SET-22, SET-24): where Local puts a center,
/// which adds, and a pivot, which is measured from there.
fn from_center(scene: &Scene, id: u64, value: DVec3) -> Result<DVec3> {
    let parent = parent_world(scene, id)?;
    let inside = inverse(parent)? * scene.world_matrix(id)?;
    let at = inside.w_axis.truncate() + own_axes(inside) * value;
    Ok(parent.transform_point3(at))
}

/// Local on items: the typed values are the position or rotation inside the
/// parent, not an offset (SET-03). Angles go straight into the channels, in
/// each item's own order (SET-05, ours).
fn write_channels(scene: &mut Scene, targets: &[u64], part: Part, value: DVec3) -> Result<()> {
    if !value.is_finite() {
        return Err("The values must be finite".into());
    }
    super::center_pivot::validate_targets(scene, targets)?;
    for &id in targets {
        let transform = &mut scene.item_mut(id).ok_or("Missing item")?.transform;
        match part {
            Part::Position => transform.translation = value,
            Part::Rotation => transform.rotation = value,
        }
    }
    Ok(())
}

impl Editor {
    /// Whether `cmd` edits pivots and nothing else.
    pub(crate) fn edits_pivots(&self, cmd: &Command) -> bool {
        match cmd {
            Command::EditCenterPivot(Edit::Bounds { subject, .. }) => *subject == Mode::Pivot,
            Command::EditCenterPivot(Edit::Set { .. }) | Command::DropAction { .. } => {
                self.scene.selection.mode == Mode::Pivot
            }
            _ => false,
        }
    }

    /// Records a one-shot pivot edit. Whatever Auto Key says, it keys the
    /// pivot channels that already have keys and no others. In Setup mode
    /// the edit changes the setup values instead, as any edit does.
    pub(crate) fn record_pivot_edit(&mut self, label: String, before: Scene) {
        let quiet = self.anim.quiet;
        if !self.scene.animation.setup {
            let at = self.key_time();
            self.scene.key_pivot_edits(&before, at);
            self.anim.quiet = true;
        }
        self.record(label, before);
        self.anim.quiet = quiet;
    }
}

fn bounds(scene: &Scene, id: u64, side: usize) -> Result<DVec3> {
    let item = scene.item(id).ok_or("Missing mesh")?;
    let world = scene.world_matrix(id)?;
    let (mut min, mut max) = (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY));
    for &point in &item.mesh.vertices {
        let point = world.transform_point3(point);
        min = min.min(point);
        max = max.max(point);
    }
    let mut point = min.midpoint(max);
    match side {
        0 => {}
        1 => point.y = max.y,
        2 => point.y = min.y,
        3 => point.x = min.x,
        4 => point.x = max.x,
        5 => point.z = max.z,
        6 => point.z = min.z,
        _ => return Err("Unknown bounding box side".into()),
    }
    Ok(point)
}

pub(crate) fn drop_action(
    scene: &mut Scene,
    action: crate::DropAction,
    sources: &[u64],
    destination: u64,
    ray: Option<crate::drop_action::Ray>,
) -> Result<()> {
    use crate::DropAction;
    if scene.selection.mode.edits_item_frame() {
        let part = match action {
            DropAction::MatchPosition => Some(Part::Position),
            DropAction::MatchRotation => Some(Part::Rotation),
            DropAction::Match | DropAction::MatchScale => {
                return Err("Use Position or Rotation to match a Center or Pivot".into());
            }
            _ => None,
        };
        if let Some(part) = part {
            return match_items(scene, sources, destination, part);
        }
    }
    scene.drop_action(action, sources, destination, ray)
}

fn match_items(scene: &mut Scene, sources: &[u64], destination: u64, part: Part) -> Result<()> {
    let subject = scene.selection.mode;
    let target = frame(scene, destination, subject)?;
    let changes = sources
        .iter()
        .copied()
        .filter(|&id| id != destination)
        .map(|id| (id, part, target))
        .collect::<Vec<_>>();
    if changes.is_empty() {
        return Err("Select the items to change, then the item to match last".into());
    }
    apply_changes(scene, subject, changes)
}

fn apply_changes(
    scene: &mut Scene,
    subject: Mode,
    mut changes: Vec<(u64, Part, DMat4)>,
) -> Result<()> {
    super::center_pivot::validate_targets(
        scene,
        &changes.iter().map(|&(id, _, _)| id).collect::<Vec<_>>(),
    )?;
    changes.sort_by_key(|&(id, _, _)| (crate::item_transform_ops::depth(scene, id), id));
    changes.dedup_by_key(|(id, _, _)| *id);
    let mut next = scene.clone();
    for (id, part, target) in changes {
        let old_frame = frame(&next, id, subject)?;
        let old_world = if subject == Mode::Pivot {
            old_frame
        } else {
            next.world_matrix(id)?
        };
        let desired = match part {
            Part::Position => {
                crate::item_shear::placed(DMat3::from_mat4(old_world), target.w_axis.truncate())
            }
            Part::Rotation => {
                let shape = DMat3::from_mat4(old_frame).transpose() * DMat3::from_mat4(old_world);
                crate::item_shear::placed(
                    DMat3::from_mat4(target) * shape,
                    old_world.w_axis.truncate(),
                )
            }
        };
        match subject {
            Mode::Center => set_center(&mut next, id, desired, CenterEdit::Command)?,
            Mode::Pivot => set_pivot(&mut next, id, desired)?,
            _ => write_item_world(&mut next, id, desired)?,
        }
    }
    *scene = next;
    Ok(())
}
