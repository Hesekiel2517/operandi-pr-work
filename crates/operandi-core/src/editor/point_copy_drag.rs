//! HM-06 / #799: start a transform tweak on copies of the selected points.
use super::*;

impl Editor {
    pub(super) fn component_copy_scene(&self) -> Result<(Scene, &'static str)> {
        let (mut scene, label, copied_loose) = self.duplicated_polygons()?;
        // Only the point-cloud path needs to assign Replica Ids. Preserve
        // the existing polygon-only copy behavior on meshes with this map.
        if copied_loose
            && let Some(target) = scene.active_mut()
            && target
                .mesh
                .attributes
                .typed_maps
                .contains_key(crate::replicator::ID_MAP)
            && let Some(with_ids) = crate::replicator::with_ids(&target.mesh)
        {
            target.mesh = with_ids.into();
        }
        Ok((scene, label))
    }

    pub(super) fn begin_point_copy_drag(&mut self) -> Result<()> {
        let live = self
            .session
            .live
            .as_ref()
            .ok_or("Activate a transform tool first")?;
        let tool = live.tool;
        let eligible = match tool {
            Tool::Move => self.only_loose_points_selected(),
            Tool::Rotate | Tool::Scale | Tool::Transform => self.has_loose_points_selected(),
            _ => false,
        };
        if !eligible {
            return Err("Select loose points in Vertex mode to drag a copy".into());
        }
        self.commit_transform_step()?;
        if let Some(targets) = self.scene.component_transform_meshes() {
            self.run_on_meshes(&targets, false, |editor| {
                editor.scene = editor.component_copy_scene()?.0;
                Ok(())
            })?;
        } else {
            self.scene = self.component_copy_scene()?.0;
        }
        self.synchronize_identities()?;
        let frame = self.pivot_frame(&self.scene, tool)?;
        let live = self
            .session
            .live
            .as_mut()
            .ok_or("No active transform tool")?;
        live.base = self.scene.clone();
        live.identity_base = Some(self.identities.current.clone());
        live.identity_preview = None;
        live.pivots = Default::default();
        live.point_copy_drag = true;
        live.action_frame = Some(frame);
        live.placed_centre = None;
        live.main_axis = None;
        self.session.last_transform_step = None;
        Ok(())
    }
}
