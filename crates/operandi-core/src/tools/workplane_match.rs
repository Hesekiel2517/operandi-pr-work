//! Set to Work Plane (MWP-01..53). The destination is a scene frame.
use super::drop_action::matched_world;
use crate::editor::{Command, Editor};
use crate::{DropAction, Mode, Result, Scene};
use glam::{DMat3, DMat4, DVec3, EulerRot};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    Selection,
    Item,
    Center,
    Pivot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchPart {
    Position,
    Rotation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchWorkplane {
    pub subject: Subject,
    pub part: MatchPart,
}

impl MatchPart {
    fn action(self) -> DropAction {
        match self {
            Self::Position => DropAction::MatchPosition,
            Self::Rotation => DropAction::MatchRotation,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Position => "To Work Plane Position",
            Self::Rotation => "To Work Plane Rotation",
        }
    }
}

/// UIC-160: the Setup form, input map, typed commands and bridge all build
/// this same scene edit (UIC-225: undoable).
pub(crate) fn command(subject: Subject, part: MatchPart) -> Command {
    Command::MatchWorkplane(MatchWorkplane { subject, part })
}

impl Editor {
    pub(crate) fn match_workplane(&mut self, edit: MatchWorkplane) -> Result<()> {
        let mut targets = self.scene.selected_items();
        if edit.subject == Subject::Selection && self.scene.selection.mode != Mode::Item {
            let selection = &self.scene.selection;
            let stack = selection.on_stack.as_deref().map(|s| {
                let selected = match selection.mode {
                    Mode::Vertex => !s.vertices.is_empty(),
                    Mode::Edge => !s.edges.is_empty(),
                    Mode::Polygon => !s.faces.is_empty(),
                    Mode::Item => false,
                };
                (s.item, selected)
            });
            targets.retain(|&id| {
                stack
                    .filter(|&(item, _)| item == id)
                    .map_or_else(|| has_components(selection, id), |(_, selected)| selected)
            });
        }
        if targets.is_empty() {
            return Ok(());
        }
        self.require_idle()?;
        self.scene.refuse_locked(&targets)?;
        targets.sort_by_key(|&id| crate::item_transform_ops::depth(&self.scene, id));
        let before = &self.scene;
        let plane = &before.workplane;
        let destination = if plane.fixed {
            if !plane.is_valid() {
                return Err("Invalid work plane".into());
            }
            crate::item_shear::placed(plane.frame(), plane.center)
        } else {
            // MWP-04, provisional for a tilted view. Automatic matching
            // uses world axes, independent of which viewport has focus.
            DMat4::IDENTITY
        };
        let mut next = before.clone();
        for id in targets {
            if edit.subject == Subject::Pivot {
                match_pivot(&mut next, id, edit.part, destination)?;
                continue;
            }
            // Read each target before changing any of its ancestors.
            let source = before.world_matrix(id)?;
            if edit.part == MatchPart::Rotation && !invertible(source) {
                return Err("Cannot match rotation with a flat item transform".into());
            }
            let world = matched_world(edit.part.action(), source, destination);
            if edit.subject == Subject::Center {
                match_center(&mut next, id, world)?;
            } else {
                next.set_matched_world(id, world)?;
            }
        }
        if next != *before {
            let before = std::mem::replace(&mut self.scene, next);
            self.record(edit.part.label().into(), before);
        }
        Ok(())
    }
}

fn has_components(selection: &crate::Selection, id: u64) -> bool {
    match selection.mode {
        Mode::Vertex => !selection.vertices_of(id).is_empty(),
        Mode::Edge => !selection.edges_of(id).is_empty(),
        Mode::Polygon => !selection.faces_of(id).is_empty(),
        Mode::Item => false,
    }
}

fn invertible(matrix: DMat4) -> bool {
    matrix.is_finite() && matrix.inverse().is_finite()
}

fn match_center(scene: &mut Scene, id: u64, world: DMat4) -> Result<()> {
    let old = scene.world_matrix(id)?;
    // A scale-relative transform solve already suppresses equivalent channels.
    let transform = scene.item(id).ok_or("Missing item")?.transform.clone();
    let children: Vec<_> = scene
        .items
        .iter()
        .filter(|item| item.parent == Some(id))
        .map(|item| Ok((item.id, scene.world_matrix(item.id)?)))
        .collect::<Result<_>>()?;
    scene.set_matched_world(id, world)?;
    let item = scene.item(id).ok_or("Missing item")?;
    if item.transform == transform {
        return Ok(());
    }
    if item.is_mesh() {
        if item.instance_of.is_some()
            || item.mesh_stack.is_some()
            || item.multires.is_some()
            || item.mesh.attributes.solid_sketch.is_some()
            || scene
                .items
                .iter()
                .any(|other| other.instance_of == Some(id))
        {
            return Err("Center matching needs an independent base mesh".into());
        }
        let actual = scene.world_matrix(id)?;
        if !invertible(actual) {
            return Err("Cannot move the center of a flat mesh transform".into());
        }
        let mesh = crate::item_transform_ops::bake_mesh(&item.mesh, actual.inverse() * old);
        scene.item_mut(id).ok_or("Missing item")?.mesh = mesh.into();
    }
    for (child, world) in children {
        scene.set_matched_world(child, world)?;
    }
    Ok(())
}

fn match_pivot(scene: &mut Scene, id: u64, part: MatchPart, target: DMat4) -> Result<()> {
    let item = scene.item(id).ok_or("Missing item")?;
    let world = scene.world_matrix(id)?;
    let parent = item
        .parent
        .map_or(Ok(DMat4::IDENTITY), |id| scene.world_matrix(id))?;
    if !invertible(parent) {
        return Err("The parent's transform can't be inverted".into());
    }
    let mut pivot = scene
        .animation
        .rig
        .pivots
        .get(&id)
        .copied()
        .unwrap_or_default();
    match part {
        MatchPart::Position => {
            // The channel origin compensates for the new pivot. Solve for
            // the offset against the evaluated local matrix that stays put.
            if !invertible(world) {
                return Err("Cannot move the pivot of a flat item transform".into());
            }
            pivot.position = world.inverse().transform_point3(target.w_axis.truncate());
        }
        MatchPart::Rotation => {
            let axes = crate::item_pivots::own_axes(parent);
            let frame = axes.transpose() * DMat3::from_mat4(target);
            let (x, y, z) = frame.to_euler(EulerRot::XYZ);
            pivot.rotation = DVec3::new(x, y, z);
        }
    }
    if pivot == Default::default() {
        scene.animation.rig.pivots.remove(&id);
    } else {
        scene.animation.rig.pivots.insert(id, pivot);
    }
    scene.set_matched_world(id, world)
}
