//! The Schematic panel's one toolbar (node graph plan 4.8, #1763; spec
//! page 03, NG-452, NG-452a, NG-466).
//!
//! Left to right: Undo, Redo; Flow → / ↓ with Arrange and its safe zone
//! right after (Sylvain, 2026-12-20); Nodes; Select; Show; Pin; Fit All,
//! Fit Selected and the zoom; then the domain's own buttons and
//! Preferences… (Node Graph). A control the active graph doesn't have yet
//! is greyed with the reason on hover (UIC-160). When the panel is too
//! narrow, whole groups fold into ⋯, least used first; Undo and Redo
//! never fold. Every control runs its command (NG-350).

use super::schematic_instances::Domain;
use crate::unavailable::Gate;
use crate::*;

/// The toolbar's groups, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Group {
    History,
    /// Flow, then Arrange and the safe zone (NG-452).
    Flow,
    Nodes,
    Select,
    Show,
    Pin,
    Frame,
    Domain,
}

pub(crate) const ORDER: [Group; 8] = [
    Group::History,
    Group::Flow,
    Group::Nodes,
    Group::Select,
    Group::Show,
    Group::Pin,
    Group::Frame,
    Group::Domain,
];

/// Folded first to last when the panel is narrow (NG-452a; Sylvain,
/// 2026-12-20): (Sides and Dots, not built yet,) Select, Pin, the view
/// toggles and framing, Nodes, then Flow with Arrange and the safe zone,
/// which fold together; the domain's own buttons last. History never
/// folds.
pub(crate) const FOLD_ORDER: [Group; 7] = [
    Group::Select,
    Group::Pin,
    Group::Show,
    Group::Frame,
    Group::Nodes,
    Group::Flow,
    Group::Domain,
];

/// Room for the ⋯ button.
const MORE_WIDTH: f32 = 28.;
/// Room a separator takes between two groups.
const GAP: f32 = 12.;

/// Which groups fold for a bar `available` wide, given each group's
/// width as last drawn (in `ORDER`).
pub(crate) fn folded(widths: &[f32; 8], available: f32) -> Vec<Group> {
    let width = |g: Group| widths[ORDER.iter().position(|&o| o == g).unwrap_or(0)];
    let mut total: f32 = widths.iter().sum();
    let mut fold = Vec::new();
    for g in FOLD_ORDER {
        if total <= available {
            break;
        }
        if fold.is_empty() {
            total += MORE_WIDTH;
        }
        total -= width(g);
        fold.push(g);
    }
    fold
}

/// Why a control is greyed on a graph that doesn't have it yet.
fn not_here(domain: Domain, what: &str) -> Option<String> {
    let graph = match domain {
        Domain::Rig => return None,
        Domain::Stack => "a Mesh Stack graph",
        Domain::Material => "a material graph",
    };
    Some(format!(
        "{what} isn't on {graph} yet: it works on rig pages"
    ))
}

impl Operandi {
    /// The toolbar, above the tabs (NG-452).
    pub(crate) fn schematic_toolbar(&mut self, ui: &mut Ui) {
        let domain = self.schematics.current_mut().domain;
        if domain == Domain::Rig {
            self.rig_bar_begin();
        }
        let mut lines = Vec::new();
        let id = self.schematic_salt("toolbar widths");
        let mut widths: [f32; 8] = ui.ctx().data(|d| d.get_temp(id)).unwrap_or_default();
        let fold = folded(&widths, ui.available_width());
        ui.horizontal(|ui| {
            for (i, &g) in ORDER.iter().enumerate() {
                if fold.contains(&g) {
                    continue;
                }
                let drawn = ui.horizontal(|ui| self.toolbar_group(ui, g, domain, &mut lines));
                widths[i] = drawn.response.rect.width() + GAP;
                ui.separator();
            }
            if fold.is_empty() {
                return;
            }
            let more = ui
                .button("⋯")
                .on_hover_text("More controls: the panel is too narrow to show them all");
            egui::Popup::menu(&more).show(|ui| {
                for g in ORDER.into_iter().filter(|g| fold.contains(g)) {
                    ui.horizontal(|ui| self.toolbar_group(ui, g, domain, &mut lines));
                }
            });
        });
        ui.ctx().data_mut(|d| d.insert_temp(id, widths));
        if !lines.is_empty() {
            ui.ctx().request_repaint();
        }
        self.schematic_run(lines);
    }

    fn toolbar_group(
        &mut self,
        ui: &mut Ui,
        group: Group,
        domain: Domain,
        lines: &mut Vec<String>,
    ) {
        match (group, domain) {
            (Group::History, _) => toolbar_history(ui, lines),
            (Group::Domain, _) => self.toolbar_domain(ui, domain, lines),
            (g, Domain::Rig) => self.rig_bar_group(ui, g, lines),
            (Group::Flow, Domain::Stack) => {
                toolbar_greyed(ui, Group::Flow, domain);
                self.stack_bar_arrange(ui, lines);
            }
            (Group::Frame, Domain::Stack) => self.stack_bar_frame(ui),
            (g, _) => toolbar_greyed(ui, g, domain),
        }
    }

    /// Arrange on a stack level; the safe zone is the rig's.
    fn stack_bar_arrange(&mut self, ui: &mut Ui, lines: &mut Vec<String>) {
        let line = self.stack_bar_arrange_line();
        let why = line
            .is_none()
            .then_some("Every node is where the layout puts it");
        if ui
            .gated(why, egui::Button::new("Arrange"))
            .on_hover_text("Put the selected nodes, or every node, back where the layout puts them (NG-212d)\noperandi.meshStack.place forget")
            .clicked()
            && let Some(line) = line
        {
            lines.push(line);
        }
        let why = not_here(Domain::Stack, "The safe zone");
        ui.gated(why.as_deref(), egui::Button::new("Gap"));
    }

    /// Fit All, Fit Selected and the zoom on a stack level.
    fn stack_bar_frame(&mut self, ui: &mut Ui) {
        if ui
            .button("Fit All")
            .on_hover_text("Frame every node (Frame All)")
            .clicked()
        {
            self.schematic.stack.fit(false);
        }
        let why = self
            .schematic
            .stack
            .selected
            .is_empty()
            .then_some("Select nodes first");
        if ui
            .gated(why, egui::Button::new("Fit Selected"))
            .on_hover_text("Frame the selected nodes (Frame Selection)")
            .clicked()
        {
            self.schematic.stack.fit(true);
        }
        if toolbar_zoom(ui, self.schematic.stack.zoom()) {
            self.schematic.stack.zoom_reset();
        }
    }

    /// The domain's own buttons, then New Window, and Follow selection on
    /// a material panel (5A).
    fn toolbar_domain(&mut self, ui: &mut Ui, domain: Domain, lines: &mut Vec<String>) {
        if domain == Domain::Rig {
            self.rig_bar_group(ui, Group::Domain, lines);
        }
        // The domains' default flow lives in Preferences, not here (NG-44,
        // NG-452): this is the way there.
        if ui
            .button("Preferences…")
            .on_hover_text("Open Preferences › Node Graph: the flow a new graph starts with, and Arrange's safe zone\npreferences")
            .clicked()
        {
            self.preferences_ui.page = crate::preferences::Page::NodeGraph;
            lines.push("preferences".into());
        }
        if ui
            .button("New Window")
            .on_hover_text("Open this level in another Schematic window, which keeps it\noperandi.graph.newWindow")
            .clicked()
        {
            self.schematic_new_window();
        }
        // Mesh stacks follow the Items list through the unpinned stack tab
        // (NG-451); Follow selection is the material panels' (5A).
        if domain != Domain::Material {
            return;
        }
        let mut follow = self.schematic_follows();
        if ui
            .checkbox(&mut follow, "Follow selection")
            .on_hover_text("On: this panel follows the Shader Tree selection, and Node View and Show as Nodes may show their material here. Off: it keeps its level\noperandi.graph.followSelection")
            .changed()
        {
            self.schematics.current_mut().follow = follow;
        }
    }
}

/// Undo and Redo, never folded.
fn toolbar_history(ui: &mut Ui, lines: &mut Vec<String>) {
    for (name, line) in [("Undo", "app.undo"), ("Redo", "app.redo")] {
        if ui.button(name).on_hover_text(line).clicked() {
            lines.push(line.into());
        }
    }
}

/// The zoom readout; true when clicked (back to 100%).
pub(crate) fn toolbar_zoom(ui: &mut Ui, zoom: f32) -> bool {
    const PERCENT: f32 = 100.;
    ui.add(egui::Button::new(format!("{:.0}%", zoom * PERCENT)).frame(false))
        .on_hover_text("The zoom. Click for 100%")
        .clicked()
}

/// A group the active graph doesn't have yet, greyed with the reason.
fn toolbar_greyed(ui: &mut Ui, group: Group, domain: Domain) {
    let labels: &[&str] = match (group, domain) {
        // A stack level has its own Arrange, drawn after these.
        (Group::Flow, Domain::Stack) => &["Flow: →", "↓"],
        (Group::Flow, _) => &["Flow: →", "↓", "Arrange"],
        (Group::Nodes, _) => &["Nodes: Compact", "Expanded"],
        (Group::Select, _) => &["Select: Box", "Lasso", "Cut"],
        (Group::Show, _) => &["Show ▾"],
        (Group::Pin, _) => &["Pin"],
        (Group::Frame, _) => &["Fit All", "Fit Selected"],
        (Group::History | Group::Domain, _) => &[],
    };
    let what = match group {
        Group::Flow if domain == Domain::Stack => "Flow",
        Group::Flow => "Flow and Arrange",
        Group::Nodes => "Compact and Expanded",
        Group::Select => "Lasso and Cut",
        Group::Show => "Values, port links and the minimap",
        Group::Pin => "Pin",
        _ => "Framing",
    };
    let why = not_here(domain, what);
    for label in labels {
        ui.gated(why.as_deref(), egui::Button::new(*label));
    }
}
