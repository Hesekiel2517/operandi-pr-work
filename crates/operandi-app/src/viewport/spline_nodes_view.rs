//! A Spline Nodes step's curve in the views (SPLINE-BEZIER.md, SPB-10,
//! SPB-20): the current one, and the setup one, dimmer, once a node has
//! moved. It shows while its mesh or one of its nodes is selected, so it
//! stays while a node is dragged.
use super::*;
use operandi_core::meshop_spline_nodes::{SPLINE_NODES_ID, curves, own_values};

impl Operandi {
    /// The nodes of every Spline Nodes step to draw, one list per step.
    pub(crate) fn shown_spline_nodes(&self) -> Vec<Vec<u64>> {
        let scene = &self.editor.scene;
        let picked = scene.selected_items();
        let steps = scene.items.iter().flat_map(|item| {
            let ops = item.mesh_stack.iter().flat_map(|s| &s.ops);
            ops.filter(|op| op.enabled && op.kind.type_id() == SPLINE_NODES_ID)
                .map(move |op| (item.id, op))
        });
        steps
            .filter_map(|(mesh, op)| Some((mesh, own_values(&op.kind.values()).ok()?.nodes)))
            .filter(|(mesh, nodes)| {
                picked.contains(mesh) || nodes.iter().any(|n| picked.contains(n))
            })
            .map(|(_, nodes)| nodes)
            .collect()
    }

    pub(super) fn draw_spline_nodes(&self, painter: &egui::Painter, r: Rect) {
        if !self.handle_preferences.unselected_shown() {
            return;
        }
        let color = palette::selection();
        for nodes in self.shown_spline_nodes() {
            let Some([setup, now]) = curves(&self.editor.scene, &nodes) else {
                continue;
            };
            let moved = setup.points() != now.points();
            let dim = moved.then(|| (&setup, color.gamma_multiply(0.4)));
            for (curve, color) in dim.into_iter().chain([(&now, color)]) {
                let stroke = Stroke::new(self.handle_preferences.line_width, color);
                for w in curve.points().windows(2) {
                    if let Some((a, b)) = self.camera.project_segment(w[0], w[1], r) {
                        painter.line_segment([a, b], stroke);
                    }
                }
            }
        }
    }
}
