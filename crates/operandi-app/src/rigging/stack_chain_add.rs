//! A selection's or a falloff's wire let go on empty space of a Mesh
//! Stack's graph (NG-173, NG-283, NG-284; Sylvain, 2026-12-31): the list
//! the Mesh Stack list's own (Add Selection) and (Add Falloff) rows open,
//! the scene's existing ones included. The one picked lands where the wire
//! was let go, wired to it: on top of the step's chain, or right below the
//! row the wire came from. One undo step.

use super::stack_canvas::box_size;
use crate::add_browser::Catalog;
use crate::items::mesh_stack_falloff_ui::{falloff_catalog, picked_edit};
use crate::items::mesh_stack_selection_ui::{picked_selection, selection_catalog};
use crate::node_canvas::model::{PortRef, Side};
use crate::*;
use eframe::egui::{Pos2, Rect};
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::stack_level::{self, FALLOFF, SELECTION, StackGraph, chain_key};

/// The Add browser's key for the chains of a stack level.
const CHAIN_ADD: &str = "stack-chain-add";
/// What the lists call an item already in the scene.
const EXISTING: &str = "existing:";

/// Where the selection or falloff picked goes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ChainAdd {
    op: OpRef,
    /// [`SELECTION`] or [`FALLOFF`].
    port: &'static str,
    /// The row it goes right below; none: on top.
    below: Option<u64>,
    /// Where the wire was let go, on the page.
    at: Pos2,
}

/// Where what is picked for a wire dragged from `from` goes; `None` when
/// it isn't a selection or falloff input.
pub(super) fn target(g: &StackGraph, from: &PortRef, at: Pos2) -> Option<ChainAdd> {
    let port = [SELECTION, FALLOFF].into_iter().find(|p| *p == from.port)?;
    let node = g.node(&from.node.0).filter(|_| from.side == Side::Input)?;
    let (op, below) = if node.role == "step" {
        (node.key.strip_prefix("op:")?.parse().ok()?, None)
    } else {
        let row = |id: &&u64| chain_key(port, **id) == node.key;
        let mut chains = g.chains.iter().filter(|c| c.port == port);
        chains.find_map(|c| Some((c.op, Some(*c.ids.iter().find(row)?))))?
    };
    let op = OpRef { item: g.item, op };
    Some(ChainAdd {
        op,
        port,
        below,
        at,
    })
}

/// The ids of the rows of `port` on step `op`, bottom first.
fn rows(a: &Operandi, op: OpRef, port: &str) -> Vec<u64> {
    let Some(op) = a.stack_op(op) else {
        return Vec::new();
    };
    if port == SELECTION {
        op.selection.iter().map(|l| l.item).collect()
    } else {
        op.falloffs.iter().map(|l| l.falloff).collect()
    }
}

/// The line taking the row on top (`id`, the `from`th) to place `to`.
fn below_line(add: &ChainAdd, id: u64, from: usize, to: usize) -> String {
    let op = format!("op:{}:{}", add.op.item, add.op.op);
    if add.port == SELECTION {
        format!("selop.edit item:{op} index:{from} position:{to}")
    } else {
        format!("meshop.falloffMove falloff:{id} position:{to} op:{op}")
    }
}

impl Operandi {
    /// A wire from `from` let go on empty space at the pointer opens the
    /// list of what can feed it. Returns whether it is such a wire.
    pub(super) fn stack_chain_add_open(&mut self, g: &StackGraph, from: &PortRef) -> bool {
        let shell = &self.schematic.stack.shell;
        let Some(add) = target(g, from, shell.pointer_page) else {
            return false;
        };
        let screen = shell.pointer;
        let (state, anchor) = self
            .add_browsers
            .entry(CHAIN_ADD)
            .or_insert_with(|| (Default::default(), Rect::NOTHING));
        state.open = true;
        state.opened();
        *anchor = Rect::from_min_size(screen, egui::Vec2::ZERO);
        self.schematic.stack.chain_add = Some(add);
        true
    }

    /// What can feed the wire: the stack list's own entries, without the
    /// ones already in the chain.
    pub(super) fn stack_chain_catalog(&self, add: &ChainAdd) -> Catalog {
        let scene = &self.editor.scene;
        let mut catalog = if add.port == SELECTION {
            selection_catalog(scene)
        } else {
            falloff_catalog(scene, self.stack_op(add.op).map(|o| o.kind.type_id()))
        };
        let there = rows(self, add.op, add.port);
        catalog.entries.retain(|e| {
            let id = e.id.strip_prefix(EXISTING).and_then(|i| i.parse().ok());
            id.is_none_or(|id: u64| !there.contains(&id))
        });
        catalog
    }

    /// Shows the open list and adds what is picked.
    pub(super) fn stack_chain_browser(&mut self, ctx: &egui::Context) {
        let Some(add) = self.schematic.stack.chain_add.clone() else {
            return;
        };
        let catalog = self.stack_chain_catalog(&add);
        let picked = self.show_add_browser(ctx, CHAIN_ADD, title(add.port), catalog);
        let open = self
            .add_browsers
            .get(CHAIN_ADD)
            .is_some_and(|(s, _)| s.open);
        if picked.is_some() || !open {
            self.schematic.stack.chain_add = None;
            if let Some((state, _)) = self.add_browsers.get_mut(CHAIN_ADD) {
                state.close();
            }
        }
        if let Some(id) = picked {
            self.stack_chain_add(&add, &id);
        }
    }

    /// Adds entry `id` of the list where `add` says.
    pub(super) fn stack_chain_add(&mut self, add: &ChainAdd, id: &str) {
        let shown = |a: &Self| stack_level::build(&a.editor, add.op.item).ok();
        let was = shown(self);
        let mark = self.editor.history_mark();
        let op = add.op;
        let command = if add.port == SELECTION {
            picked_selection(id).map(|edit| Command::MeshOpSelOp { op, edit })
        } else {
            picked_edit(id, op).map(|edit| Command::MeshOpFalloff(Box::new(edit)))
        };
        let Some(command) = command else {
            return;
        };
        self.run(command);
        // The new row is the top one.
        let rows = rows(self, op, add.port);
        let Some((&new, top)) = rows.last().zip(rows.len().checked_sub(1)) else {
            return;
        };
        if self.editor.steps_since(mark) == 0 {
            return;
        }
        let below = add
            .below
            .and_then(|b| rows.iter().position(|r| *r == b))
            .filter(|at| *at < top);
        if let Some(to) = below {
            self.execute(&below_line(add, new, top, to));
        }
        let key = chain_key(add.port, new);
        // One another step reads already is on the page: it stays put.
        let there = was.is_some_and(|g| g.node(&key).is_some());
        let size = shown(self).and_then(|g| g.node(&key).map(box_size));
        if let Some([w, _]) = size.filter(|_| !there) {
            // Its output is on its right, where the wire ends.
            let at = Pos2::new(add.at.x - w, add.at.y);
            let level = stack_level::address(op.item);
            self.execute(&super::stack_add::place_line(&level, [(key.clone(), at)]));
        }
        operandi_core::command_exec::fold_steps(&mut self.editor, mark, title(add.port));
        self.schematic.stack.shell.select_only(Some(key), None);
    }
}

fn title(port: &str) -> &'static str {
    if port == SELECTION {
        "Add Selection"
    } else {
        "Add Falloff"
    }
}

#[cfg(test)]
#[path = "stack_chain_add_tests.rs"]
mod tests;
