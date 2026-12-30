//! Modifier extras for the transform tools (HM rules, Jason 2026-11-07):
//! Shift-drag continues the drag just committed (HM-02), middle-drag starts
//! from the previous drag's values (HM-04), and Ctrl+Shift in a component
//! mode drags a copy of the selected polygons (HM-06), or of selected loose
//! points (#799).
use crate::*;
use std::collections::BTreeSet;

/// One committed Move/Rotate/Scale/Transform drag: where it started, the
/// values it reached and the scene it left.
#[derive(Clone, PartialEq)]
pub struct TransformStep {
    pub tool: Tool,
    pub base: Scene,
    pub params: Parameters,
    pub action_frame: Option<ActionFrame>,
    /// The centre a press had placed for that drag, if any (Item mode
    /// reads it: one centre for every item).
    pub placed_centre: Option<glam::DVec3>,
    /// Automatic's main axis as that press set it (RBQ-2).
    pub main_axis: Option<u8>,
    pub identity_base: Option<IdentityScene>,
    pub applied: bool,
    pub(crate) point_copy_drag: bool,
    /// Only a released viewport drag (3D or UV) can be refined in Tool
    /// Properties.
    pub(crate) editable_in_fields: bool,
    /// FSD-20/23: a click off the handles or switching the falloff off kept
    /// what the drags did. The fields read 0 again, and neither the falloff
    /// nor the next drag of a handle takes the drags up. Middle-click can
    /// still repeat them.
    pub(crate) ended: bool,
    /// The step applies while its result matches the visible scene, including
    /// when in-tool Undo or Redo restores both.
    pub after: Scene,
}

/// What a drag of a handle changes, for [`Editor::next_drag_adds_up`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DragPart {
    Move,
    /// A ring.
    Turn,
    /// One, two or all axes.
    Scale,
    /// A handle whose second drag wasn't measured.
    Other,
}

impl TransformStep {
    /// The total move, turn and scale so far.
    fn totals(&self) -> (glam::DVec3, glam::DVec3, glam::DVec3) {
        const NONE: glam::DVec3 = glam::DVec3::ZERO;
        const FULL: glam::DVec3 = glam::DVec3::ONE;
        let p = &self.params;
        match self.tool {
            Tool::Rotate => (NONE, p.delta, FULL),
            Tool::Scale => (NONE, NONE, p.delta),
            Tool::Transform => (p.delta, p.rotation_delta, p.scale_delta),
            _ => (p.delta, NONE, FULL),
        }
    }

    /// FSD-06/08/09: whether a drag of `part` goes on from these totals.
    /// Scale together with a move or a turn wasn't measured.
    fn takes(&self, part: DragPart) -> bool {
        let (moved, turned, scaled) = self.totals();
        match part {
            DragPart::Move | DragPart::Turn => scaled == glam::DVec3::ONE,
            DragPart::Scale => moved == glam::DVec3::ZERO && turned == glam::DVec3::ZERO,
            DragPart::Other => false,
        }
    }

    /// Whether the handle is where this step left it: an Action Center
    /// picked or placed since then starts a new total.
    fn left_handle_at(&self, live: &Live) -> bool {
        let mut frame = self.action_frame;
        if matches!(self.tool, Tool::Move | Tool::Transform)
            && let Some(frame) = frame.as_mut()
        {
            frame.center += frame.basis * self.params.delta;
        }
        frame == live.action_frame && self.placed_centre == live.placed_centre
    }

    fn resume(&self, live: &Live) -> Live {
        let mut next = live.clone();
        next.base = self.base.clone();
        // The saved falloff curves are not the drag's work: an edit since
        // then stays.
        next.base
            .tool_curve_stack
            .clone_from(&live.base.tool_curve_stack);
        next.params = self.params.clone();
        // Element Move's options are the next grab's; the element taken up
        // again keeps the weights of its own (`tweak_plan`).
        next.params.tweak_options = live.params.tweak_options;
        next.action_frame = self.action_frame;
        next.placed_centre = self.placed_centre;
        next.main_axis = self.main_axis;
        next.identity_base = self.identity_base.clone();
        next.identity_preview = None;
        next.applied = self.applied;
        next.point_copy_drag = self.point_copy_drag;
        next
    }
}

impl Parameters {
    /// Back to no move, turn or scale, for `tool`'s next drag.
    pub(crate) fn forget_drag(&mut self, tool: Tool) {
        self.delta = if tool == Tool::Scale {
            glam::DVec3::ONE
        } else {
            glam::DVec3::ZERO
        };
        self.rotation_delta = glam::DVec3::ZERO;
        self.scale_delta = glam::DVec3::ONE;
        // Box Transform (UVT-43): the next drag starts from the moved box;
        // a set pivot moves with it.
        let b = self.uv_box;
        self.uv_box = crate::uv_box::BoxTransform {
            pivot: b.pivot.map(|p| p + b.offset),
            show_rotation_handle: b.show_rotation_handle,
            snap_angle: b.snap_angle,
            ..Default::default()
        };
    }
}

impl Editor {
    /// When the drag in progress starts a new move, turn or scale from the
    /// last one's result, the values it started from. `None` for the tool's
    /// first drag and for one that goes on from the last one's values.
    pub fn new_drag_start(&self) -> Option<Parameters> {
        let live = self.session.live.as_ref()?;
        let step = self.session.last_transform_step.as_deref()?;
        let starts = live.applied && live.tool == step.tool && live.tool.transforms_items();
        (starts && live.base == step.after).then(|| {
            let mut params = live.params.clone();
            params.forget_drag(live.tool);
            params
        })
    }

    /// The last committed step of the live transform tool, if it is still
    /// the latest change and no drag is in progress.
    fn current_transform_step(&self) -> Option<(&Live, &TransformStep)> {
        let live = self
            .session
            .live
            .as_ref()
            .filter(|l| l.tool.is_transform() && l.tool != Tool::Tweak)?;
        if live.base != self.scene {
            return None;
        }
        let step = self
            .session
            .last_transform_step
            .as_deref()
            .filter(|s| s.tool == live.tool && s.after == self.scene)?;
        Some((live, step))
    }

    fn editable_transform_step(&self) -> Option<(&Live, &TransformStep)> {
        let live = self.session.live.as_ref()?;
        if !live.tool.transforms_items() {
            return None;
        }
        let neutral = if live.tool == Tool::Scale {
            glam::DVec3::ONE
        } else {
            glam::DVec3::ZERO
        };
        // A still click can preview the neutral values for the next drag.
        if live.applied
            && (live.params.delta != neutral
                || live.params.rotation_delta != glam::DVec3::ZERO
                || live.params.scale_delta != glam::DVec3::ONE)
        {
            return None;
        }
        // A tool put back in the other space (UV or 3D) starts from 0 there.
        self.current_transform_step().filter(|(live, step)| {
            step.editable_in_fields
                && !step.ended
                && step.params.uv.is_some() == live.params.uv.is_some()
        })
    }

    /// UIC-76/114: transform fields, in 3D and in UV (#2621), describe the
    /// last drag while the handles are ready for a fresh drag from its
    /// result.
    pub fn transform_field_params(&self) -> Option<&Parameters> {
        self.editable_transform_step().map(|(_, step)| &step.params)
    }

    /// The element Element Move holds after a click or a drag, with how far
    /// it has moved in `delta` (EMV-31..34); `None` until something is held.
    pub fn held_element(&self) -> Option<&Parameters> {
        let live = self.session.live.as_ref()?;
        if live.tool == Tool::Tweak && live.params.holds() {
            return Some(&live.params);
        }
        self.held_element_step().map(|(_, step)| &step.params)
    }

    /// The values that move the held element on, for
    /// `Command::AdjustTransformStep` or a drag of its handle: `delta` is
    /// its whole offset (EMV-32).
    pub fn held_element_params(&self) -> Option<Parameters> {
        let live = self.session.live.as_ref()?;
        let mut params = self.held_element()?.clone();
        params.tweak_options = live.params.tweak_options;
        Some(params)
    }

    fn held_element_step(&self) -> Option<(&Live, &TransformStep)> {
        let live = self.session.live.as_ref()?;
        if live.tool != Tool::Tweak || live.base != self.scene {
            return None;
        }
        let step = self.session.last_transform_step.as_deref()?;
        let current = step.tool == Tool::Tweak
            && step.params.holds()
            && step.editable_in_fields
            && step.after == self.scene
            && step.params.uv.is_some() == live.params.uv.is_some()
            // Slip UVs, Normal and Morph changed since then are for the next
            // grab: taking this one up again would put the old ones back.
            && step.params.slip_uvs == live.params.slip_uvs
            && step.params.hands_on == live.params.hands_on
            // So is Symmetry, which a held item doesn't have.
            && (step.params.tweak.is_none()
                || step
                    .params
                    .tweak_plan
                    .as_ref()
                    .is_some_and(|plan| plan.symmetry == self.active_symmetry()));
        current.then_some((live, step))
    }

    pub(crate) fn resume_editable_transform_step(&mut self) -> Result<()> {
        let (live, step) = self
            .editable_transform_step()
            .or_else(|| self.held_element_step())
            .ok_or("No recent transform to adjust")?;
        self.session.live = Some(step.resume(live));
        Ok(())
    }

    /// HM-02: take up the last committed drag again, so a Shift-drag adds to
    /// its values. With nothing to continue the next drag starts fresh.
    pub(crate) fn continue_transform_step(&mut self) -> Result<()> {
        let latest = self.current_transform_step();
        let Some((live, step)) = latest.or_else(|| self.held_element_step()) else {
            return Ok(());
        };
        self.session.live = Some(step.resume(live));
        Ok(())
    }

    /// FSD-01/02/06: whether a plain drag of a handle goes on from the last
    /// one, so the total is worked out from the original points and their
    /// weights there. A fresh drag would take its weights at the moved
    /// points, and dragging back would not return to the start. This is the
    /// one place that decides when the total goes on; what isn't measured
    /// starts fresh.
    pub fn next_drag_adds_up(&self, part: DragPart) -> bool {
        let measured_falloff = self.added_falloffs.is_empty()
            && matches!(
                self.spatial_falloff,
                Some(Falloff::Linear(_) | Falloff::Radial(_))
            );
        // Tool presets (Twist, Soft Drag) have rules of their own.
        measured_falloff
            && self.session.preset.is_none()
            && self.current_transform_step().is_some_and(|(live, step)| {
                !live.applied
                    && !step.ended
                    && !step.point_copy_drag
                    && step.params.uv.is_none()
                    && step.base.selection.mode != Mode::Item
                    && step.left_handle_at(live)
                    && step.takes(part)
            })
    }

    /// FSD-20/23: keep what the drags did and start a new total from there.
    pub fn end_transform_total(&mut self) {
        if let Some(step) = self.session.last_transform_step.as_mut()
            && !step.ended
            && step.tool.transforms_items()
            && step.params.uv.is_none()
            && step.base.selection.mode != Mode::Item
        {
            std::sync::Arc::make_mut(step).ended = true;
        }
    }

    /// The released drag that a falloff change still works out again from the
    /// points it began at (FSD-10). An ended one stays as it is.
    fn reweighted_transform_step(&self) -> Option<(&Live, &TransformStep)> {
        self.current_transform_step().filter(|(live, step)| {
            !live.applied
                && !step.ended
                && step.base.selection.mode != Mode::Item
                && step.params.uv.is_none()
        })
    }

    /// Where the falloff's weights are read for the edit in progress: the
    /// points the tool started from, or the ones the drags so far did while
    /// a falloff change still updates them (`reapply_transform_falloff`).
    /// Otherwise the mesh as it is now.
    pub(crate) fn falloff_fit_scene(&self) -> &Scene {
        if let Some(live) = self.session.live.as_ref().filter(|l| l.applied) {
            return &live.base;
        }
        self.reweighted_transform_step()
            .map_or(&self.scene, |(_, step)| &step.base)
    }

    /// #741 / UIC-307: falloff changes update the open tool's latest drag.
    /// A pending transform already re-previews in the falloff command.
    pub(crate) fn reapply_transform_falloff(&mut self) -> Result<()> {
        let Some((live, step)) = self.reweighted_transform_step() else {
            return Ok(());
        };
        let resumed = step.resume(live);
        let editable_in_fields = step.editable_in_fields;
        let params = resumed.params.clone();
        self.session.live = Some(resumed);
        // Use the normal preview inside this falloff command's transaction.
        // Dispatching a new Preview would record a separate in-tool tweak.
        self.preview(params, false)?;
        // Keep the drag's values even when the new weights hide its effect.
        self.finish_transform_step(true, editable_in_fields)
    }

    /// #2721: a press that starts a fresh drag with new falloff weights
    /// (Soft Drag's circle, the Element falloff's pick) leaves the drags
    /// before it alone: moving the falloff no longer reweights the last one.
    /// A drag that moved nothing is put back to its start.
    pub fn forget_transform_step(&mut self) {
        self.session.last_transform_step = None;
        if let Some(live) = self.session.live.as_mut()
            && live.tool.transforms_items()
            && live.applied
            && live.preview_error.is_none()
            && live.base == self.scene
        {
            live.params.delta = if live.tool == Tool::Scale {
                glam::DVec3::ONE
            } else {
                glam::DVec3::ZERO
            };
            live.params.rotation_delta = glam::DVec3::ZERO;
            live.params.scale_delta = glam::DVec3::ONE;
            live.applied = false;
        }
    }

    /// HM-04: the live tool's values with the previous drag's amounts
    /// applied again from where the tool is now, for a middle-drag or
    /// middle-click. The caller previews them.
    pub fn repeat_transform_params(&self) -> Result<Parameters> {
        let (live, step) = self
            .current_transform_step()
            .ok_or("Nothing to repeat yet: drag the tool once first")?;
        let mut params = live.params.clone();
        params.delta = step.params.delta;
        params.rotation_delta = step.params.rotation_delta;
        params.scale_delta = step.params.scale_delta;
        Ok(params)
    }

    /// #799: a Move keeps DT-23 if any selected vertex has edges.
    pub fn only_loose_points_selected(&self) -> bool {
        self.point_copy_selection()
            .is_some_and(|(loose, attached)| loose && !attached)
    }

    pub fn has_loose_points_selected(&self) -> bool {
        self.point_copy_selection().is_some_and(|(loose, _)| loose)
    }

    fn point_copy_selection(&self) -> Option<(bool, bool)> {
        let selection = &self.scene.selection;
        if selection.mode != Mode::Vertex {
            return None;
        }
        let mut loose = false;
        let mut attached = false;
        for id in self.scene.active_meshes() {
            let item = self.scene.item(id)?;
            let points = selection.vertices_of(id);
            if points.is_empty() {
                continue;
            }
            let used = item.mesh.used_points();
            for &point in points {
                match used.get(point as usize) {
                    Some(false) => loose = true,
                    Some(true) => attached = true,
                    None => return None,
                }
            }
        }
        Some((loose, attached))
    }

    /// HM-06 / #799: copy whole selected polygons and, in Vertex mode,
    /// loose points with their vertex maps. Return the result for the
    /// editor to publish, along with whether
    /// the edit includes a point-cloud copy.
    pub(crate) fn duplicated_polygons(&self) -> Result<(Scene, &'static str, bool)> {
        let sel = &self.scene.selection;
        let mode = sel.mode;
        let item = self
            .scene
            .active()
            .filter(|i| i.is_mesh() && self.scene.shows_to_edit(i))
            .ok_or("Select a visible mesh to copy polygons from")?;
        let mesh = &item.mesh;
        // #799: loose points (a point cloud's) are copied on their own.
        let loose: BTreeSet<u32> = if mode == Mode::Vertex {
            let used = mesh.used_points();
            sel.vertices
                .iter()
                .copied()
                .filter(|&v| used.get(v as usize) == Some(&false))
                .collect()
        } else {
            BTreeSet::new()
        };
        let faces: BTreeSet<usize> = match mode {
            Mode::Item | Mode::Center | Mode::Pivot => {
                return Err(
                    "Ctrl+Shift-drag copies polygons in Vertex, Edge or Polygon mode".into(),
                );
            }
            Mode::Polygon => sel.faces.iter().map(|&f| f as usize).collect(),
            Mode::Vertex => {
                let points: BTreeSet<u32> = sel.vertices.iter().copied().collect();
                (0..mesh.faces.len())
                    .filter(|&f| {
                        !mesh.is_polyline(f)
                            && mesh.faces[f].vertices.iter().all(|v| points.contains(v))
                    })
                    .collect()
            }
            Mode::Edge => {
                let edges: BTreeSet<(u32, u32)> = sel
                    .edges
                    .iter()
                    .map(|&(a, b)| (a.min(b), a.max(b)))
                    .collect();
                (0..mesh.faces.len())
                    .filter(|&f| {
                        let v = &mesh.faces[f].vertices;
                        !mesh.is_polyline(f)
                            && (0..v.len()).all(|i| {
                                let (a, b) = (v[i], v[(i + 1) % v.len()]);
                                edges.contains(&(a.min(b), a.max(b)))
                            })
                    })
                    .collect()
            }
        };
        if faces.is_empty() && loose.is_empty() {
            return Err(
                "Nothing whole to copy: select loose points or all points or edges of a polygon"
                    .into(),
            );
        }
        let kept = crate::clipboard::whole_faces(mesh, |f| faces.contains(&f));
        let (copy, _) = crate::clipboard::subset(mesh, &kept, &loose)?;
        let (point_start, face_start) = (mesh.vertices.len() as u32, mesh.faces.len() as u32);
        let copy_faces: Vec<Vec<u32>> = copy
            .faces
            .iter()
            .map(|f| f.vertices.iter().map(|v| v + point_start).collect())
            .collect();
        let added_points = copy.vertices.len() as u32;
        let mut scene = self.scene.clone();
        let target = scene.active_mut().ok_or("Select a mesh")?;
        crate::append_mesh(&mut target.mesh, copy)?;
        let s = &mut scene.selection;
        s.vertices.clear();
        s.edges.clear();
        s.faces.clear();
        match mode {
            Mode::Polygon => {
                s.faces = (face_start..face_start + copy_faces.len() as u32).collect();
            }
            Mode::Vertex => s.vertices = (point_start..point_start + added_points).collect(),
            _ => {
                let mut edges: BTreeSet<(u32, u32)> = BTreeSet::new();
                for f in &copy_faces {
                    for i in 0..f.len() {
                        let (a, b) = (f[i], f[(i + 1) % f.len()]);
                        edges.insert((a.min(b), a.max(b)));
                    }
                }
                s.edges = edges.into_iter().collect();
            }
        }
        scene.validate()?;
        let label = if copy_faces.is_empty() {
            "Duplicate Points"
        } else {
            "Duplicate Polygons"
        };
        Ok((scene, label, !loose.is_empty()))
    }
}
