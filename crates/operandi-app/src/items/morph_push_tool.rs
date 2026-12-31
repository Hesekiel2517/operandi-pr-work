//! Morph Push in the view (MORPH-PUSH.md, MCG-12, MCG-13): drag right to
//! push the picked morph out, left to pull it in. One drag is one undo step
//! and one `morph.push` line. The numbers are the Morph Push… menu's
//! (vertex_map_forms.rs).
use crate::create_utility::{Utility, UtilityDrag};
use crate::tool_form::{self as tf, ToolForm};
use crate::*;
use operandi_core::scene_items::morph_push::MorphPush;

/// The tool's Tool Properties.
pub(super) fn morph_push_form(f: &mut ToolForm<Utility>) {
    let read = |u: &Utility| match u {
        Utility::MorphPush(p) => *p,
        _ => MorphPush::default(),
    };
    fn edit(u: &mut Utility, change: impl Fn(&mut MorphPush)) {
        if let Utility::MorphPush(p) = u {
            change(p);
        }
    }
    f.field(
        tf::number(
            "morph_push_distance",
            "Distance",
            crate::form::Unit::Distance,
            move |u: &Utility| read(u).distance,
            |u, v| {
                edit(u, |p| p.distance = v);
                Ok(())
            },
        )
        .tip("How far the morph was pushed since the tool came on; a drag goes on from here"),
    )
    .field(
        tf::check(
            "morph_push_absolute",
            "Absolute",
            move |u: &Utility| read(u).absolute,
            |u, on| edit(u, |p| p.absolute = on),
        )
        .tip("Replace the move a point has instead of adding to it"),
    )
    .field(
        tf::check(
            "morph_push_existing",
            "Push Existing Directions",
            move |u: &Utility| read(u).push_existing,
            |u, on| edit(u, |p| p.push_existing = on),
        )
        .tip("Push along the move a point already has, where it has one"),
    )
    .field(
        tf::check(
            "morph_push_angle",
            "Angle Correction",
            move |u: &Utility| read(u).angle_correction,
            |u, on| edit(u, |p| p.angle_correction = on),
        )
        .tip("Push corners and folds farther than flat parts"),
    )
    .note("Drag right in the view to push the picked morph out, left to pull it in. The switches count from the next drag.");
}

/// What brings the morph from Distance `from` to `to`'s: the whole of it
/// with Absolute, else only the difference.
fn step(from: MorphPush, to: MorphPush) -> MorphPush {
    if to.absolute {
        return to;
    }
    MorphPush {
        distance: to.distance - from.distance,
        ..to
    }
}

impl Operandi {
    /// The menu's switches, with nothing pushed yet.
    pub(super) fn morph_push_start(&self) -> MorphPush {
        MorphPush {
            distance: 0.,
            ..self.vertex_maps.drafts.push
        }
    }

    /// A changed field: a new Distance pushes by the difference.
    pub(super) fn publish_morph_push(&mut self, to: MorphPush) -> Result<()> {
        let Some(Utility::MorphPush(from)) = self.utility else {
            return Ok(());
        };
        if to.distance != from.distance && !self.run_ok(Command::PushMorph(step(from, to))) {
            return Err(self.status.clone());
        }
        self.keep_morph_push(to);
        Ok(())
    }

    fn keep_morph_push(&mut self, push: MorphPush) {
        self.utility = Some(Utility::MorphPush(push));
        let drafts = &mut self.vertex_maps.drafts.push;
        *drafts = MorphPush {
            distance: drafts.distance,
            ..push
        };
    }

    pub(super) fn morph_push_press(&mut self, push: MorphPush) -> input::GestureKind {
        if self.editor.picked_morphs.is_empty() {
            self.status = "Select a morph map first".into();
            return input::GestureKind::Blocked;
        }
        self.morph_push_from = Some(self.editor.scene.clone());
        input::GestureKind::Utility(UtilityDrag::MorphPush(push))
    }

    /// Only left and right count (MCG-12), by the size a pixel has at the
    /// mesh, as in the other distance drags.
    pub(super) fn morph_push_drag(&mut self, from: MorphPush, pixels: f32, r: Rect) {
        let Some(Utility::MorphPush(now)) = self.utility else {
            return;
        };
        let Some(scale) = self.morph_push_scale(r) else {
            return;
        };
        let Some(scene) = &self.morph_push_from else {
            return;
        };
        let to = MorphPush {
            distance: from.distance + f64::from(pixels) * scale,
            ..now
        };
        match self.editor.preview_morph_push(scene, step(from, to)) {
            Ok(()) => {
                self.utility = Some(Utility::MorphPush(to));
                let shown = operandi_core::units::format_distance(to.distance);
                self.status = format!("Morph Push · Distance {shown}");
            }
            Err(e) => self.status = e,
        }
    }

    /// Meters per pixel at the middle of the active mesh.
    fn morph_push_scale(&self, r: Rect) -> Option<f64> {
        let item = self.editor.scene.active()?;
        let (low, high) = item.mesh.bounds()?;
        let world = self.editor.scene.world_matrix(item.id).ok()?;
        let middle = world.transform_point3((low + high) / 2.);
        self.camera.metres_per_pixel(middle, r)
    }

    /// The drag as one command, run on the scene it began with.
    pub(super) fn morph_push_release(&mut self, from: MorphPush) {
        let Some(scene) = self.morph_push_from.take() else {
            return;
        };
        self.editor.scene = scene;
        let Some(Utility::MorphPush(to)) = self.utility else {
            return;
        };
        if to.distance != from.distance && self.run_ok(Command::PushMorph(step(from, to))) {
            self.keep_morph_push(to);
        }
    }

    /// The tool goes off in the middle of a drag: nothing changed.
    pub(super) fn cancel_morph_push_drag(&mut self) {
        if let Some(scene) = self.morph_push_from.take() {
            self.editor.scene = scene;
        }
    }
}

#[cfg(test)]
#[path = "morph_push_tool_tests.rs"]
mod tests;
