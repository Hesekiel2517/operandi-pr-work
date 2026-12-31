//! A Node Material graph's state over its canvas (NG-311f, #2727): why it
//! can't be edited, why it doesn't render, and which layers share it, with
//! Make Unique. Nothing shows on a graph one layer uses that edits and
//! renders. Core has the answers (`mtlx_graph::GraphLevel`).
use crate::Operandi;
use crate::nodes::material_level::{MaterialLevel, address, inside};
use crate::theme;
use eframe::egui::Ui;
use operandi_core::nodes::graph_model::NodeKey;
use operandi_core::nodes::make_unique;
use operandi_core::nodes::mtlx_graph::GraphLevel;
use operandi_core::shader_tree::{NodeId, NodeKind};

const MAKE_UNIQUE: &str = "Make Unique";

/// What a click on the state lines asks for.
enum Ask {
    /// Select this layer in the Shader Tree.
    Layer(NodeId),
    /// Give this layer its own copy of the graph.
    Unique(NodeId),
    /// Select and frame the node of the problem at this place.
    Problem(usize),
}

/// The problem the line shows: the one last asked for, while it's there.
fn problem_at(state: &MaterialLevel, level: &GraphLevel) -> usize {
    state.problem % level.problems.len().max(1)
}

/// Why the graph doesn't render, one problem at a time.
fn problem_line(ui: &mut Ui, level: &GraphLevel, at: usize) -> Option<Ask> {
    let problem = level.problems.get(at)?;
    let count = level.problems.len();
    let mut ask = None;
    ui.horizontal_wrapped(|ui| {
        ui.colored_label(theme::error(), format!("Not rendering: {}", problem.reason));
        // One inside a group has no node here to show.
        if problem.node.is_some() {
            let show = ui
                .button("Show")
                .on_hover_text("Select this node and frame it");
            ask = show.clicked().then_some(Ask::Problem(at));
        }
        if count > 1 {
            let next = ui.button(format!("Next ({} of {count})", at + 1));
            if next.on_hover_text("Show the next problem").clicked() {
                ask = Some(Ask::Problem((at + 1) % count));
            }
        }
    });
    ask
}

/// One row per layer; the one clicked.
fn layer_list(
    ui: &mut Ui,
    layers: &[(NodeId, String)],
    selected: Option<NodeId>,
) -> Option<NodeId> {
    let mut picked = None;
    for (id, name) in layers {
        if ui.selectable_label(selected == Some(*id), name).clicked() {
            picked = Some(*id);
            ui.close();
        }
    }
    picked
}

/// The layers sharing the graph. `layer` is the one Make Unique is for;
/// with none, it asks.
fn shared_line(
    ui: &mut Ui,
    layers: &[(NodeId, String)],
    layer: Option<NodeId>,
    editable: bool,
) -> Option<Ask> {
    let mut ask = None;
    ui.horizontal_wrapped(|ui| {
        let users = format!("Used by {} layers", layers.len());
        let list = ui.menu_button(users, |ui| layer_list(ui, layers, layer));
        list.response
            .on_hover_text("See which layers, and select one in the Shader Tree");
        ask = list.inner.flatten().map(Ask::Layer);
        // A copy of a graph that can't be edited can't be edited either.
        if !editable {
            return;
        }
        ui.label("An edit here changes them all.");
        let named = layers.iter().find(|(id, _)| Some(*id) == layer);
        let Some((id, name)) = named else {
            let list = ui.menu_button(format!("{MAKE_UNIQUE} ▾"), |ui| {
                ui.weak("Give a copy to");
                layer_list(ui, layers, None)
            });
            let tip = format!(
                "Choose the layer that gets its own copy of the graph\n{}",
                make_unique::NAME
            );
            list.response.on_hover_text(tip);
            ask = ask.take().or(list.inner.flatten().map(Ask::Unique));
            return;
        };
        let tip = format!(
            "Give {name} its own copy of the graph, so editing it leaves the others alone\n{} layer:{id}",
            make_unique::NAME
        );
        if ui.button(MAKE_UNIQUE).on_hover_text(tip).clicked() {
            ask = Some(Ask::Unique(*id));
        }
    });
    ask
}

/// Why the graph stops at node `key`, one line per reason.
pub(super) fn node_problem(level: &GraphLevel, key: &NodeKey) -> Option<String> {
    let named = level
        .problems
        .iter()
        .filter(|p| p.node.as_ref() == Some(key));
    let mut why: Vec<&str> = named.map(|p| p.reason.as_str()).collect();
    if why.is_empty() {
        why.extend(level.broken.get(key).map(String::as_str));
    }
    (!why.is_empty()).then(|| why.join("\n"))
}

impl Operandi {
    /// The state lines over the canvas.
    pub(super) fn material_state_lines(&mut self, ui: &mut Ui, level: &GraphLevel) {
        let state = &mut self.graph_window.level;
        if let Some(why) = &level.read_only {
            let why = format!("Read only. {why}");
            state.refusal.banner(ui, &why, |_| {});
        }
        let mut ask = problem_line(ui, level, problem_at(state, level));
        if level.used_by.len() > 1 {
            let layers = self.material_layer_names(level);
            let layer = self.material_unique_layer(level);
            let asked = shared_line(ui, &layers, layer, level.read_only.is_none());
            ask = asked.or(ask);
        }
        match ask {
            Some(Ask::Layer(id)) => self.material_select_layer(id),
            Some(Ask::Unique(id)) => self.material_make_unique(id),
            Some(Ask::Problem(at)) => self.material_show_problem(level, at),
            None => {}
        }
    }

    fn material_layer_names(&self, level: &GraphLevel) -> Vec<(NodeId, String)> {
        let tree = &self.editor.scene.shader_tree;
        let layers = level.used_by.iter().filter_map(|id| tree.get(*id));
        layers.map(|n| (n.id, n.name.clone())).collect()
    }

    /// The layer Make Unique is for: the one selected in the Shader Tree,
    /// if it uses the graph. A graph opened another way doesn't say which
    /// layer is meant.
    pub(super) fn material_unique_layer(&self, level: &GraphLevel) -> Option<NodeId> {
        let last = self.shading.selected.last().copied();
        last.filter(|id| level.used_by.contains(id))
    }

    /// Selects `layer` in the Shader Tree, and shows its graph's values
    /// from it.
    pub(super) fn material_select_layer(&mut self, layer: NodeId) {
        let shading = &mut self.shading;
        shading.environment = None;
        shading.graph = None;
        shading.selected = vec![layer];
        shading.anchor = Some(layer);
        self.graph_window.layer = Some(layer);
        self.graph_window.followed = Some(layer);
    }

    /// Gives `layer` its own copy of the graph shown, and shows the copy.
    pub(super) fn material_make_unique(&mut self, layer: NodeId) {
        let graph_of = |app: &Self| {
            let tree = &app.editor.scene.shader_tree;
            tree.node_material_graph(layer).map(|g| g.id)
        };
        let before = graph_of(self);
        self.execute(&format!("{} layer:{layer}", make_unique::NAME));
        // Refused: the status says why.
        if graph_of(self) == before {
            return;
        }
        self.material_select_layer(layer);
        self.material_follow_layer();
        let name = self.editor.scene.shader_tree.get(layer);
        let name = name.map_or("The layer", |n| n.name.as_str());
        self.status = format!("{name} has its own copy of the graph now");
    }

    /// Selects and frames the node of the problem at place `at`.
    pub(super) fn material_show_problem(&mut self, level: &GraphLevel, at: usize) {
        let state = &mut self.graph_window.level;
        state.problem = at;
        let problem = level.problems.get(at);
        if let Some(node) = problem.and_then(|p| p.node.as_ref()) {
            state.shell.select_only(Some(node.to_string()), None);
            state.shell.fit(true);
            // The window holds the view between frames; 0 asks for a fit.
            self.graph_window.zoom = 0.;
        }
    }

    /// The layer the graph was opened from may have another graph now: Make
    /// Unique, its undo and its redo all change it. The view and its tab
    /// stay with the layer, at the same place.
    pub(crate) fn material_follow_layer(&mut self) {
        let tree = &self.editor.scene.shader_tree;
        let w = &self.graph_window;
        let (Some(shown), Some(layer), None) = (w.graph, w.layer, w.group) else {
            return;
        };
        let kind = tree.get(layer).map(|n| &n.kind);
        let Some(NodeKind::NodeMaterial(m)) = kind else {
            return;
        };
        let Some(now) = m.graph.filter(|g| *g != shown) else {
            return;
        };
        if tree.node_graphs.get(now).is_none() {
            return;
        }
        let inside = inside(tree, &address(now, &w.inside)).unwrap_or_default();
        let w = &mut self.graph_window;
        w.graph = Some(now);
        w.inside = inside;
        let tabs = &mut self.schematics.current_mut().tabs;
        tabs.material_graph_changed(shown, now);
    }
}

#[cfg(test)]
#[path = "material_state_tests.rs"]
mod tests;
