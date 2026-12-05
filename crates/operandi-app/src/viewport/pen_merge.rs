//! Pen Merge in the viewport (drag-tool parity v0.2, DT-15): with Merge on,
//! a click on an existing point of the mesh, or within `PEN_MERGE_PX` of
//! it, is placed exactly on that point; Drop then reuses it
//! (`operandi_core` `pen_merge`).
use super::*;

/// DT-25 (measured, provisional): a click this close to a mesh point, in
/// view points, reuses it. The reference reused the point at 20 px and not
/// at 30 px (v0.2's 5 px only tried 0 and 5); 25 px splits the gap.
pub(crate) const PEN_MERGE_PX: f32 = 25.;

impl Operandi {
    /// The world position of the visible mesh point nearest `pos` within
    /// `PEN_MERGE_PX`, when the Pen's Merge is on.
    pub(super) fn pen_merge_point(&self, pos: Pos2, r: Rect) -> Option<DVec3> {
        let draft = self.editor.session.pen_draft.as_ref()?;
        if !draft.options().merge {
            return None;
        }
        let item = self.editor.scene.active()?;
        let matrix = self.editor.scene.world_matrix(item.id).ok()?;
        let surface = self.pick_surface();
        let mut best: Option<(f32, DVec3)> = None;
        for &local in &item.mesh.vertices {
            let world = matrix.transform_point3(local);
            let Some((at, _)) = self.camera.project(world, r) else {
                continue;
            };
            let d = at.distance(pos);
            if d <= best.map_or(PEN_MERGE_PX, |b| b.0) && surface.visible(&self.camera, world, r) {
                best = Some((d, world));
            }
        }
        best.map(|b| b.1)
    }
}
