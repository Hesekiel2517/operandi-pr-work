//! A Spline Nodes or Bezier Nodes step's curve in the views
//! (SPLINE-BEZIER.md, SPB-10, SPB-20): the current one, and the setup one,
//! dimmer, once a node has moved. It shows while its mesh or one of its
//! nodes is selected, so it stays while a node is dragged. A selected Bezier
//! node also shows its two tangents, to drag when no tool is on (SPB-40).
use super::*;
use operandi_core::meshop_spline_nodes::{BEZIER_NODES_ID, curves, is_node_step, own_values};
use operandi_core::node_tangents::{has_tangents, tangents};

/// A drag on one end of a node's tangents: the node, the side, the tangent
/// at the press and the undo gesture the drag folds into.
#[derive(Clone, Copy, Debug)]
pub(crate) struct TangentGrab {
    item: u64,
    pub(crate) outgoing: bool,
    start: DVec3,
    /// Where the pressed end was, in the world.
    at: DVec3,
    gesture: u64,
}

/// The nodes of one step, and whether its curve is a Bezier curve.
pub(crate) struct ShownNodes {
    pub(crate) nodes: Vec<u64>,
    bezier: bool,
}

impl Operandi {
    /// The nodes of every node step to draw, one entry per step.
    pub(crate) fn shown_spline_nodes(&self) -> Vec<ShownNodes> {
        let scene = &self.editor.scene;
        let picked = scene.selected_items();
        let steps = scene.items.iter().flat_map(|item| {
            let ops = item.mesh_stack.iter().flat_map(|s| &s.ops);
            ops.filter(|op| op.enabled && is_node_step(op.kind.type_id()))
                .map(move |op| (item.id, op))
        });
        steps
            .filter_map(|(mesh, op)| {
                let nodes = own_values(&op.kind.values()).ok()?.nodes;
                let bezier = op.kind.type_id() == BEZIER_NODES_ID;
                (picked.contains(&mesh) || nodes.iter().any(|n| picked.contains(n)))
                    .then_some(ShownNodes { nodes, bezier })
            })
            .collect()
    }

    /// The selected nodes' tangent ends in the world: the node, whether it
    /// is the outgoing one, the node's place and the end's. Empty while a
    /// tool is on, whose own handles take the presses.
    pub(crate) fn tangent_handles(&self) -> Vec<(u64, bool, [DVec3; 2])> {
        let session = &self.editor.session;
        if !self.handle_preferences.unselected_shown()
            || session.live.is_some()
            || session.has_active_task()
        {
            return Vec::new();
        }
        let scene = &self.editor.scene;
        let nodes = scene.selected_items().into_iter();
        nodes
            .filter(|&id| has_tangents(scene, id))
            .filter_map(|id| Some((id, scene.world_matrix(id).ok()?.w_axis.truncate())))
            .flat_map(|(id, node)| {
                let [arriving, leaving] = tangents(scene, id, false);
                [(false, arriving), (true, leaving)].map(|(out, t)| (id, out, [node, node + t]))
            })
            .collect()
    }

    /// The tangent end under `pos` (UIC-76: before the item below it).
    pub(crate) fn tangent_hit(&self, pos: Pos2, r: Rect) -> Option<TangentGrab> {
        let reach = self.handle_preferences.small_point_hit;
        let near = |(item, outgoing, [node, at]): (u64, bool, [DVec3; 2])| {
            let far = self.camera.project(at, r)?.0.distance(pos);
            let grab = TangentGrab {
                item,
                outgoing,
                start: at - node,
                at,
                gesture: 0,
            };
            (far <= reach).then_some((far, grab))
        };
        let nearest = (self.tangent_handles().into_iter())
            .filter_map(near)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        nearest.map(|(_, grab)| TangentGrab {
            gesture: crate::colour_field::next_gesture(),
            ..grab
        })
    }

    /// A drag from `from` to `to` in the plane of the screen, one undo step
    /// (SAFE-13).
    pub(crate) fn drag_tangent(&mut self, grab: &TangentGrab, from: Pos2, to: Pos2, r: Rect) {
        let Some(scale) = self.camera.metres_per_pixel(grab.at, r) else {
            return;
        };
        let (_, right, up, _) = self.camera.basis();
        let d = to - from;
        let by = (right * d.x as f64 - up * d.y as f64) * scale;
        let previous = self.editor.history.undo_fold.replace(grab.gesture);
        self.run(Command::SetNodeTangent {
            item: grab.item,
            outgoing: grab.outgoing,
            to: grab.start + by,
        });
        self.editor.history.undo_fold = previous;
    }

    pub(super) fn draw_spline_nodes(&self, painter: &egui::Painter, r: Rect) {
        if !self.handle_preferences.unselected_shown() {
            return;
        }
        let color = palette::selection();
        for shown in self.shown_spline_nodes() {
            let Some([setup, now]) = curves(&self.editor.scene, &shown.nodes, shown.bezier) else {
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
        self.draw_tangents(painter, r);
    }

    fn draw_tangents(&self, painter: &egui::Painter, r: Rect) {
        let color = palette::selection();
        let stroke = Stroke::new(self.handle_preferences.line_width, color);
        for (_, _, [node, at]) in self.tangent_handles() {
            if let Some((a, b)) = self.camera.project_segment(node, at, r) {
                painter.line_segment([a, b], stroke);
            }
            if let Some((q, _)) = self.camera.project(at, r) {
                let size = self.handle_preferences.small_point_size() * self.handle_zoom_at(at);
                painter.rect_filled(Rect::from_center_size(q, vec2(size, size)), 0., color);
            }
        }
    }
}
