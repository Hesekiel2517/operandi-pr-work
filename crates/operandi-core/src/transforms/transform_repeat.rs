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
    /// The step applies while its result matches the visible scene, including
    /// when in-tool Undo or Redo restores both.
    pub after: Scene,
}

impl TransformStep {
    fn resume(&self, live: &Live) -> Live {
        let mut next = live.clone();
        next.base = self.base.clone();
        next.params = self.params.clone();
        next.action_frame = self.action_frame;
        next.placed_centre = self.placed_centre;
        next.main_axis = self.main_axis;
        next.identity_base = self.identity_base.clone();
        next.identity_preview = None;
        next.applied = self.applied;
        next
    }
}

impl Editor {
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

    /// HM-02: take up the last committed drag again, so a Shift-drag adds to
    /// its values. With nothing to continue the next drag starts fresh.
    pub(crate) fn continue_transform_step(&mut self) -> Result<()> {
        let Some((live, step)) = self.current_transform_step() else {
            return Ok(());
        };
        self.session.live = Some(step.resume(live));
        Ok(())
    }

    /// #741 / UIC-307: falloff changes update the open tool's latest drag.
    /// A pending transform already re-previews in the falloff command.
    pub(crate) fn reapply_transform_falloff(&mut self) -> Result<()> {
        let Some((live, step)) = self.current_transform_step() else {
            return Ok(());
        };
        if live.applied || step.base.selection.mode == Mode::Item || step.params.uv.is_some() {
            return Ok(());
        }
        let resumed = step.resume(live);
        let params = resumed.params.clone();
        self.session.live = Some(resumed);
        // Use the normal preview inside this falloff command's transaction.
        // Dispatching a new Preview would record a separate in-tool tweak.
        self.preview(params, false)?;
        // Keep the drag's values even when the new weights hide its effect.
        self.finish_transform_step(true)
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

    /// Whether Vertex mode has points selected on the active mesh and no
    /// polygon uses any of them (a point cloud's points). A Ctrl+Shift Move
    /// then copies them (#799) instead of sliding them along their edges
    /// (DT-23), which loose points don't have.
    pub fn only_loose_points_selected(&self) -> bool {
        let sel = &self.scene.selection;
        let Some(item) = self.scene.active().filter(|i| i.is_mesh()) else {
            return false;
        };
        if sel.mode != Mode::Vertex || sel.vertices.is_empty() {
            return false;
        }
        let used = item.mesh.used_points();
        sel.vertices
            .iter()
            .all(|&v| used.get(v as usize) == Some(&false))
    }

    /// HM-06 in a component mode: copy the whole polygons the selection
    /// covers into the same mesh, as one undo step, and select the copy in
    /// the current mode. Vertex and Edge mode copy the polygons whose points
    /// or edges are all selected. Vertex mode also copies the selected
    /// points no polygon uses, such as an Instancer's point cloud (#799),
    /// with their vertex maps; on a cloud with stable instance ids the
    /// copies get ids of their own.
    pub(crate) fn duplicate_selected_polygons(&mut self) -> Result<()> {
        self.require_idle()?;
        let sel = &self.scene.selection;
        let mode = sel.mode;
        let item = self
            .scene
            .active()
            .filter(|i| i.is_mesh() && self.scene.shows(i))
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
            Mode::Item => {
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
                "Nothing whole to copy: Ctrl+Shift-drag copies complete polygons, so select every point or edge of at least one polygon"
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
        // A copied point carries its source's Replica Id; give it its own
        // so the source's copy keeps its random values (#799).
        if target
            .mesh
            .attributes
            .typed_maps
            .contains_key(crate::replicator::ID_MAP)
            && let Some(with_ids) = crate::replicator::with_ids(&target.mesh)
        {
            target.mesh = with_ids.into();
        }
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
        let before = std::mem::replace(&mut self.scene, scene);
        let label = if copy_faces.is_empty() {
            "Duplicate Points"
        } else {
            "Duplicate Polygons"
        };
        self.record(label.into(), before);
        Ok(())
    }
}
