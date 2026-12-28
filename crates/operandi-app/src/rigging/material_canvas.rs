//! A Node Material's graph on the shared Schematic level (node graph plan
//! 3.6 step 2, #2548; spec page 05 section 3, NG-311): draws what
//! `nodes/material_level.rs` reads, selects on it and goes into its groups.
//! Its values edit in the nodes and in the side panel
//! (`material_values.rs`); wires and moves come with the next steps.
use super::material_values::{self, Edits};
use super::schematic_canvas::{PresetNav, rig_style};
use crate::Operandi;
use crate::node_canvas::canvas::{BoxFrame, CanvasInput};
use crate::node_canvas::events::CanvasEvent;
use crate::nodes::material_level::{VALUES_ONLY, address, blender_scope, inside, step_into};
use crate::nodes::node_material_ui::node_values;
use crate::nodes::schematic_level::{FitWords, level_style};
use crate::theme;
use eframe::egui::{self, Ui};
use operandi_core::nodes::mtlx_graph::GraphLevel;
use operandi_core::shader_tree::NodeKind;
use std::sync::Arc;

/// The side panel's width when first shown, in points.
const VALUES_W: f32 = 220.;

/// The toolbar's Fit group on a material graph.
const FIT_WORDS: FitWords = FitWords {
    select_first: "Select a node first",
    fit_selected: "Fit Selected: frame the selected nodes (Frame Selection)",
};

/// Why the graph doesn't render, one line each.
fn problem_lines(ui: &mut Ui, level: &GraphLevel) {
    for p in &level.problems {
        ui.colored_label(theme::error(), &p.reason);
    }
}

impl Operandi {
    /// The Node Material level's body on the current Schematic panel.
    pub(crate) fn material_level_body(&mut self, ui: &mut Ui) {
        let level = match self.material_level() {
            Ok(level) => level,
            Err(e) => {
                ui.colored_label(theme::error(), e);
                return;
            }
        };
        let mut edits = Edits::new();
        self.material_values_panel(ui, &level, &mut edits);
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show_inside(ui, |ui| self.material_canvas(ui, &level, &mut edits));
        self.material_values_edit(&level, edits);
        self.material_release_held(ui);
    }

    /// The panel on the right: the graph's name and state, and the selected
    /// node's values.
    fn material_values_panel(&mut self, ui: &mut Ui, level: &GraphLevel, edits: &mut Edits) {
        let id = self.schematic_salt("node-graph-values");
        let w = &self.graph_window;
        let tree = &self.editor.scene.shader_tree;
        let Some(graph) = w.graph.and_then(|g| tree.node_graphs.get(g)) else {
            return;
        };
        let layer = (w.layer.and_then(|l| tree.get(l))).and_then(|n| match &n.kind {
            NodeKind::NodeMaterial(m) if m.graph == w.graph => Some(m),
            _ => None,
        });
        let selected = &w.level.shell.selected;
        let one = selected.first().filter(|_| selected.len() == 1);
        let node = one.and_then(|key| {
            let nodes = level.graph.nodes.iter();
            nodes.into_iter().find(|n| n.key.to_string() == *key)
        });
        egui::SidePanel::right(id)
            .default_width(VALUES_W)
            .resizable(true)
            .show_inside(ui, |ui| {
                ui.strong(&level.name);
                ui.weak(level.read_only.as_deref().unwrap_or(VALUES_ONLY));
                problem_lines(ui, level);
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| match node {
                    _ if selected.len() > 1 => {
                        ui.weak(format!("{} nodes selected", selected.len()));
                    }
                    Some(n) if graph.materialx.is_some() => {
                        material_values::panel(ui, level, n, w.level.held.as_ref(), edits);
                    }
                    // A Blender-style node also has settings, ramps and
                    // pictures; with no node, the graph's exposed inputs.
                    n => {
                        let shown = blender_scope(graph, &address(graph.id, &w.inside));
                        let nodes = &shown.material.nodes;
                        let at = n.and_then(|n| nodes.iter().position(|m| m.name == n.label));
                        node_values(ui, &shown, at, layer);
                    }
                });
            });
    }

    fn material_canvas(&mut self, ui: &mut Ui, level: &Arc<GraphLevel>, edits: &mut Edits) {
        let mut style = level_style(rig_style(ui), self.wire_spread_of());
        style.locked_drag = Some(VALUES_ONLY);
        let tool = self
            .graph_window
            .level
            .shell
            .tool(self.ui_preferences.graph_lasso);
        self.graph_window.level_view_in();
        let model = self.graph_window.level.model(level);
        let fields = self.graph_window.level.fields();
        let shell = &mut self.graph_window.level.shell;
        let input = CanvasInput {
            model: &model,
            style: &style,
            nav: &PresetNav(&self.input_preferences),
            accepts: &|_, _| false,
            tool: Some(tool),
            outside_wire: None,
            pinned: None,
        };
        let mut extras =
            |ui: &mut Ui, f: BoxFrame| material_values::show_fields(ui, &f, &fields, edits);
        let out = shell.show(ui, &input, &mut extras);
        self.graph_window.level_view_out();
        for event in out.events {
            if let Some(event) = self.graph_window.level.shell.take_selection(event) {
                self.material_event(event);
            }
        }
    }

    pub(super) fn material_event(&mut self, event: CanvasEvent) {
        match event {
            CanvasEvent::Clicked(hits) => {
                let wire = hits.wire.filter(|_| hits.node.is_none());
                let node = hits.node.map(|n| n.0);
                self.graph_window.level.shell.clicked(node, wire);
            }
            // Reported only for a box that opens a group (NG-153).
            CanvasEvent::OpenLevel(id) => self.material_go_in(&id.0),
            CanvasEvent::Cut { wires } if wires.is_empty() => {}
            CanvasEvent::Cut { .. } => self.material_refuse(),
            CanvasEvent::DeleteKey { .. } => {
                let shell = &self.graph_window.level.shell;
                if !(shell.selected.is_empty() && shell.selected_wires.is_empty()) {
                    self.material_refuse();
                }
            }
            CanvasEvent::Refused(why) => self.status = why,
            _ => {}
        }
    }

    /// An edit this level can't make: why, the graph's own reason first.
    fn material_refuse(&mut self) {
        let level = self.material_level().ok();
        let own = level.and_then(|l| l.read_only.clone());
        self.status = own.unwrap_or_else(|| VALUES_ONLY.into());
    }

    /// Goes into the group card `key` (NG-153).
    pub(crate) fn material_go_in(&mut self, key: &str) {
        let w = &self.graph_window;
        let graph = w.graph.and_then(|id| {
            let graphs = &self.editor.scene.shader_tree.node_graphs;
            graphs.get(id)
        });
        let Some(graph) = graph else {
            return;
        };
        let mut to = address(graph.id, &w.inside);
        let Some(step) = step_into(graph, &to, key) else {
            self.status = "This node opens no level".into();
            return;
        };
        to.path.push(step);
        let Some(inside) = inside(&self.editor.scene.shader_tree, &to) else {
            self.status = format!("There is no level {to}");
            return;
        };
        let w = &mut self.graph_window;
        w.inside = inside;
        w.pan = egui::Vec2::ZERO;
        w.zoom = 0.;
    }

    /// Fit All, Fit Selected and the zoom on a material graph.
    pub(crate) fn material_bar_frame(&mut self, ui: &mut Ui) {
        let w = &mut self.graph_window;
        w.level_view_in();
        w.level.shell.bar_frame(ui, &FIT_WORDS);
        w.level_view_out();
    }
}

#[cfg(test)]
#[path = "material_canvas_tests.rs"]
pub(super) mod tests;
