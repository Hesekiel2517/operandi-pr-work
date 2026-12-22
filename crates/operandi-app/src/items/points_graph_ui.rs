//! The Points view (Particles & Replicator concept step 4, test build,
//! provisional): an Instancer's point chain drawn as nodes and wires under
//! its Operators stack, from the same graph scripts read with
//! `operandi.graph.query level:points:<id>` (points_graph.rs in core).
//! Columns run from the source on the left to the Instancer on the right;
//! the falloffs and the prototype sit below the node they feed. A click on
//! a node selects its item; editing goes through the stack's buttons, so
//! the view and the stack never disagree. If the domain stays, it moves
//! into the Schematic as its own level.
use crate::*;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use operandi_core::nodes::graph_model::{Direction, Graph};
use operandi_core::nodes::points_graph;
use std::collections::HashMap;

const NODE: Vec2 = Vec2::new(118., 44.);
const GAP: Vec2 = Vec2::new(30., 22.);

/// Where each node sits: the chain in one row, the others below the node
/// they feed.
fn layout(graph: &Graph) -> HashMap<String, Pos2> {
    let mut at = HashMap::new();
    let mut column = 0.;
    for n in &graph.nodes {
        let key = n.key.to_string();
        let fed = graph
            .wires
            .iter()
            .find(|w| w.from.node == n.key && w.from.port != points_graph::POINTS);
        let in_chain =
            n.port(Direction::Output, points_graph::POINTS).is_some() || n.kind == "instancer";
        if in_chain && fed.is_none() {
            at.insert(key, Pos2::new(column * (NODE.x + GAP.x), 0.));
            column += 1.;
        }
    }
    let mut below: HashMap<String, f32> = HashMap::new();
    for n in &graph.nodes {
        let key = n.key.to_string();
        if at.contains_key(&key) {
            continue;
        }
        let x = graph
            .wires
            .iter()
            .find(|w| w.from.node == n.key)
            .and_then(|w| at.get(&w.to.node.to_string()))
            .map_or(0., |p| p.x);
        let row = below.entry(format!("{x}")).or_insert(0.);
        *row += 1.;
        at.insert(key, Pos2::new(x, *row * (NODE.y + GAP.y)));
    }
    at
}

impl Operandi {
    /// The Points view of Instancer `item`.
    pub(crate) fn points_graph_view(&mut self, ui: &mut Ui, item: &operandi_core::Item) {
        let Some(graph) = points_graph::build(&self.editor.scene, item.id) else {
            return;
        };
        let selected = self.editor.scene.selection.item;
        let mut pick: Option<String> = None;
        crate::form::rows::section(ui, "Points Graph", true, |ui| {
            let at = layout(&graph);
            let size =
                at.values().fold(Vec2::ZERO, |s, p| s.max(p.to_vec2())) + NODE + Vec2::splat(8.);
            let (rect, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width().max(size.x), size.y),
                Sense::hover(),
            );
            let painter = ui.painter_at(rect);
            let origin = rect.min + Vec2::splat(4.);
            let visuals = ui.visuals().clone();
            let boxes: HashMap<String, Rect> = at
                .iter()
                .map(|(k, p)| (k.clone(), Rect::from_min_size(origin + p.to_vec2(), NODE)))
                .collect();
            for w in &graph.wires {
                let (Some(a), Some(b)) = (
                    boxes.get(&w.from.node.to_string()),
                    boxes.get(&w.to.node.to_string()),
                ) else {
                    continue;
                };
                let (from, to) = if (a.center().y - b.center().y).abs() < 1. {
                    (a.right_center(), b.left_center())
                } else {
                    (a.center_top(), b.center_bottom())
                };
                let colour = if w.from.port == points_graph::POINTS {
                    visuals.selection.bg_fill
                } else {
                    visuals.weak_text_color()
                };
                painter.line_segment([from, to], Stroke::new(2_f32, colour));
            }
            for n in &graph.nodes {
                let key = n.key.to_string();
                let Some(r) = boxes.get(&key) else { continue };
                let id: Option<u64> = n.key.target.id.parse().ok();
                let response = ui.interact(*r, ui.id().with(("points-node", &key)), Sense::click());
                let on = id.is_some() && id == selected;
                let fill = if on {
                    visuals.selection.bg_fill.gamma_multiply(0.5)
                } else {
                    visuals.widgets.inactive.bg_fill
                };
                let edge = if n.broken {
                    Color32::RED
                } else {
                    visuals.widgets.inactive.bg_stroke.color
                };
                painter.rect(
                    *r,
                    4.,
                    fill,
                    Stroke::new(1_f32, edge),
                    egui::StrokeKind::Inside,
                );
                let text = visuals.text_color();
                painter.text(
                    r.left_top() + Vec2::new(6., 5.),
                    Align2::LEFT_TOP,
                    &n.label,
                    FontId::proportional(12.),
                    text,
                );
                let detail = n.detail.clone().unwrap_or_else(|| n.kind.clone());
                painter.text(
                    r.left_bottom() + Vec2::new(6., -5.),
                    Align2::LEFT_BOTTOM,
                    detail,
                    FontId::proportional(10.),
                    visuals.weak_text_color(),
                );
                if response.on_hover_text("Click to select").clicked()
                    && let Some(id) = id
                {
                    pick = Some(format!("select.item item:{id}"));
                }
            }
        });
        if let Some(line) = pick {
            self.run_command_line(&line);
        }
    }
}
