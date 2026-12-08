//! MeshBlend tapered strips' Start marker (#115 B-5): while a tapered strip
//! is selected (Pick Strips or its panel row), a small dot marks its Start
//! end, where Start Width applies. Strips that aren't tapered, and rings
//! (no ends, B-6), show none. Drawn over the view like other handles; it
//! isn't picked.
use crate::items::meshblend_strip_pick::StripPick;
use eframe::egui::{Painter, Rect, Stroke};
use glam::DVec3;
use operandi_core::Scene;
use operandi_core::meshblend::op::last_strips;
use operandi_core::meshblend::recipe_of;

/// The marker's radius in points: a little larger than a point dot, so it
/// reads against the selected strip's highlight.
const START_MARK_RADIUS: f32 = 4.5;
/// Width of its dark outline, in points, so it shows on light surfaces.
const START_MARK_OUTLINE: f32 = 1.5;

/// Where the Start markers go, in world space: the Start end of each
/// selected strip of the picked MeshBlend Item whose override tapers.
pub(crate) fn start_marks(scene: &Scene, pick: &StripPick) -> Vec<DVec3> {
    let Some(item) = pick.item() else {
        return Vec::new();
    };
    if pick.selected.is_empty() {
        return Vec::new();
    }
    let Some((op, recipe)) = recipe_of(scene, item) else {
        return Vec::new();
    };
    let Some(values) = scene
        .item(item)
        .and_then(|i| i.mesh_stack.as_ref())
        .and_then(|s| s.ops.iter().find(|o| o.id == op))
        .map(|o| o.kind.values())
    else {
        return Vec::new();
    };
    let Ok(matrix) = scene.world_matrix(item) else {
        return Vec::new();
    };
    last_strips(&values)
        .into_iter()
        .filter(|s| pick.is_selected(&s.id))
        .filter(|s| recipe.strip_override(&s.id).is_some_and(|o| o.taper))
        .filter_map(|s| s.start)
        .map(|p| matrix.transform_point3(p))
        .collect()
}

impl crate::Operandi {
    /// Draws the Start markers of the selected tapered strips.
    pub(crate) fn draw_strip_starts(&self, painter: &Painter, r: Rect) {
        let fill = crate::theme::viewport::selection();
        let outline = Stroke::new(START_MARK_OUTLINE, eframe::egui::Color32::BLACK);
        for p in start_marks(&self.editor.scene, &self.strip_pick) {
            if let Some((at, _)) = self.camera.project(p, r) {
                painter.circle(at, START_MARK_RADIUS, fill, outline);
            }
        }
    }
}
