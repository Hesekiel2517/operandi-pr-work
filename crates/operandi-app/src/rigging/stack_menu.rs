//! The Mesh Stack level's right-click menu (node graph plan 4.4, #1406;
//! spec NG-288). Every entry runs the same command as the Mesh Stack
//! list's own menu, so the two views agree and each pick is one undo
//! step (UIC-244):
//!
//! - a step: Freeze (bake it and every step below it into the Base Mesh;
//!   later steps stay live), Duplicate and Freeze, Delete;
//! - Result: Freeze All (bake the top step, so the whole stack);
//! - a linked mesh: Go In (its own stack level), Unlink;
//! - a selection or falloff row: Unlink;
//! - Base Mesh or the background: a hint, so the menu is never empty
//!   (UIC-07).

use crate::*;
use eframe::egui::Ui;
use operandi_core::stack_level::{StackGraph, StackNode};

/// The tooltip under Freeze, naming the spec's action.
const FREEZE_TIP: &str = "Bake into Base Mesh: this step and every step below it become plain \
geometry; later steps stay live (NG-288)\ndeformer.freeze";

impl Operandi {
    /// Shows the open menu, if any; returns the picked entry's lines.
    pub(super) fn stack_menu(
        &mut self,
        ui: &Ui,
        g: &StackGraph,
        level: &str,
        item: u64,
    ) -> Vec<String> {
        let mut lines = Vec::new();
        let Some((key, at)) = self.schematic.stack.menu.clone() else {
            return lines;
        };
        let node = key.as_deref().and_then(|k| g.node(k));
        let mut close = false;
        egui::Area::new(egui::Id::new("stack_level_menu"))
            .fixed_pos(at)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    close = menu_entries(ui, g, node, level, item, &mut lines);
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                });
            });
        if close || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.schematic.stack.menu = None;
        }
        if !lines.is_empty() {
            self.schematic.stack.selected.clear();
        }
        lines
    }
}

/// The entries for `node` (None: the background). Returns whether one
/// was picked; its lines go in `lines`.
fn menu_entries(
    ui: &mut Ui,
    g: &StackGraph,
    node: Option<&StackNode>,
    level: &str,
    item: u64,
    lines: &mut Vec<String>,
) -> bool {
    let delete = |key: &str| format!("operandi.graph.delete level:{level} nodes:{{{key}}}");
    match node.map(|n| (n.role, n)) {
        Some(("step", n)) => {
            let freeze = freeze_line(item, &n.key);
            if ui.button("Freeze").on_hover_text(FREEZE_TIP).clicked() {
                lines.push(freeze);
                return true;
            }
            if ui
                .button("Duplicate and Freeze")
                .on_hover_text("A new mesh item with this step and those below it baked; this one is left as it is\ndeformer.freeze duplicate:true")
                .clicked()
            {
                lines.push(format!("{freeze} duplicate:true"));
                return true;
            }
            ui.separator();
            if ui
                .button("Delete")
                .on_hover_text("operandi.graph.delete")
                .clicked()
            {
                lines.push(delete(&n.key));
                return true;
            }
        }
        Some(("result", _)) => match g.nodes.iter().rev().find(|n| n.role == "step") {
            Some(top) => {
                if ui
                    .button("Freeze All")
                    .on_hover_text(
                        "Bake the whole stack into the Base Mesh (NG-288)\ndeformer.freeze",
                    )
                    .clicked()
                {
                    lines.push(freeze_line(item, &top.key));
                    return true;
                }
            }
            None => {
                ui.weak("The stack is empty");
            }
        },
        Some(("item", n)) => {
            if let Some(id) = n.key.strip_prefix("item:")
                && ui
                    .button("Go In")
                    .on_hover_text("This mesh's own stack\noperandi.graph.openLevel")
                    .clicked()
            {
                lines.push(format!("operandi.graph.openLevel level:stack:{id}"));
                return true;
            }
            if ui
                .button("Unlink")
                .on_hover_text("operandi.graph.delete")
                .clicked()
            {
                lines.push(delete(&n.key));
                return true;
            }
        }
        Some((_, n)) if n.key.starts_with("sel:") || n.key.starts_with("falloff:") => {
            if ui
                .button("Unlink")
                .on_hover_text("Take this row off its step\noperandi.graph.delete")
                .clicked()
            {
                lines.push(delete(&n.key));
                return true;
            }
        }
        _ => {
            ui.weak("Right-click a step to Freeze it");
        }
    }
    false
}

/// Freezes step `key` (`op:<id>`) of `item` and every step below it:
/// the Mesh Stack list's Freeze line, one undo step (NG-288).
pub(super) fn freeze_line(item: u64, key: &str) -> String {
    let op = key.strip_prefix("op:").unwrap_or(key);
    format!("deformer.freeze deformer:op:{item}:{op}")
}
