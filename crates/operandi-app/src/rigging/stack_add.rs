//! Adding and moving steps on the Mesh Stack level (node graph plan 4.6;
//! spec NG-170..173, NG-280). Both run the Mesh Stack's own lines through
//! `operandi_core::stack_steps`, so each is one undo step and the Mesh
//! Stack list follows:
//!
//! - **add**: Tab over the canvas, right-click > Add Step…, or a `mesh`
//!   wire dropped on empty space opens the Add Mesh Operation browser,
//!   the same list as the Mesh Stack's Add Operator (NG-170), search
//!   first (NG-171). A step dropped from a node's `mesh` output goes
//!   right after that node; from a `mesh` input, right before it
//!   (NG-173). Otherwise it goes after the selected step, or at the top;
//! - **move**: drag a step box along the chain; where its middle is let
//!   go, among the other steps, is its new place in the stack (NG-280).
//!   A cancelled drag changes nothing. Layout is still worked out from the
//!   stack, so the box then snaps to its new place.

use super::stack_canvas::StackLevel;
use crate::node_canvas::model::{PortRef, Side};
use crate::*;
use eframe::egui::{Pos2, Rect};
use operandi_core::stack_level::{MESH, RESULT, StackGraph};
use operandi_core::stack_steps;

/// The Add browser's key for the stack level.
const STACK_ADD: &str = "stack-add";

/// Where a step added from a wire dragged from `from` goes: `Some(after)`
/// (`after` None = the top of the stack), or `None` when the wire isn't
/// the chain's (NG-173).
pub(super) fn after_for_wire(g: &StackGraph, from: &PortRef) -> Option<Option<String>> {
    if from.port != MESH {
        return None;
    }
    let node = g.node(&from.node.0)?;
    match (from.side, node.role) {
        (Side::Output, "base" | "step") => Some(Some(node.key.clone())),
        (Side::Input, "result") => Some(None),
        // Right before a step: right after what feeds it.
        (Side::Input, "step") => g
            .wires
            .iter()
            .find(|w| w.to == node.key && w.to_port == MESH)
            .map(|w| Some(w.from.clone())),
        _ => None,
    }
}

/// The place in the stack (0 = right above the Base Mesh) of step `key`
/// let go with its middle at page x `middle`: how many other steps sit
/// left of it. `chain` is every chain node's key and middle x.
pub(super) fn drop_position(chain: &[(String, f32)], key: &str, middle: f32) -> usize {
    chain
        .iter()
        .filter(|(k, _)| k != key && k.starts_with("op:"))
        .filter(|(_, x)| *x < middle)
        .count()
}

impl StackLevel {
    /// The step after which a new one goes when nothing else says: the
    /// selected step, else the top of the stack.
    pub(super) fn add_after_selection(&self, g: &StackGraph) -> Option<String> {
        self.selected
            .iter()
            .find(|k| k.starts_with("op:") && g.node(k).is_some())
            .cloned()
    }
}

impl Operandi {
    /// Opens the Add Mesh Operation browser at `at` (on screen); the step
    /// picked goes after `after` (None: the top).
    pub(super) fn stack_add_open(&mut self, after: Option<String>, at: Pos2) {
        let (state, anchor) = self
            .add_browsers
            .entry(STACK_ADD)
            .or_insert_with(|| (Default::default(), Rect::NOTHING));
        state.open = true;
        state.opened();
        *anchor = Rect::from_min_size(at, egui::Vec2::ZERO);
        self.schematic.stack.add_after = Some(after);
    }

    /// Shows the open Add browser; returns the picked step's lines.
    pub(super) fn stack_add_browser(&mut self, ctx: &egui::Context, level: &str) -> Vec<String> {
        let Some(after) = self.schematic.stack.add_after.clone() else {
            return Vec::new();
        };
        let mut catalog = crate::items::mesh_stack_ui::operator_catalog();
        let kinds = stack_steps::kinds();
        let addable = |id: &str| {
            kinds
                .as_array()
                .is_some_and(|k| k.iter().any(|k| k["kind"] == id))
        };
        catalog.entries.retain(|e| addable(&e.id));
        let picked = self.show_add_browser(ctx, STACK_ADD, "Add Mesh Operation", catalog);
        let open = self
            .add_browsers
            .get(STACK_ADD)
            .is_some_and(|(s, _)| s.open);
        if picked.is_some() || !open {
            self.schematic.stack.add_after = None;
            if let Some((state, _)) = self.add_browsers.get_mut(STACK_ADD) {
                state.close();
            }
        }
        let Some(kind) = picked else {
            return Vec::new();
        };
        self.schematic.stack.selected.clear();
        let after = after.map_or_else(String::new, |a| format!(" after:{a}"));
        vec![format!(
            "operandi.graph.add level:{level} kind:{kind}{after}"
        )]
    }
}

/// Every chain node (Base Mesh, steps, Result) and its box's middle x.
pub(super) fn chain_middles(g: &StackGraph, places: &[Pos2], width: f32) -> Vec<(String, f32)> {
    g.nodes
        .iter()
        .zip(places)
        .filter(|(n, _)| matches!(n.role, "base" | "step") || n.key == RESULT)
        .map(|(n, p)| (n.key.clone(), p.x + width * 0.5))
        .collect()
}

/// The line that moves step `key`, let go with its middle at page x
/// `middle`, to its new place; nothing when the place didn't change.
pub(super) fn move_lines(
    g: &StackGraph,
    chain: &[(String, f32)],
    key: &str,
    middle: f32,
) -> Vec<String> {
    let position = drop_position(chain, key, middle);
    stack_steps::move_to(g, key, position).map_or_else(|_| Vec::new(), |(_, lines)| lines)
}
