//! The end of a Mesh Stack as the Schematic shows it (NG-467a; Sylvain,
//! 2026-12-29). The graph keeps a `result` node, which scripts name, but
//! it isn't drawn: the node the stack ends at is wired straight to the
//! stack's `mesh` output, the port of the tab's right column or of the
//! frame on a rig page. A wire let go there ends the stack at its step;
//! the steps past it stay in place, dimmed, and aren't evaluated.

use super::stack_canvas::box_size;
use super::stack_frames::MESH_OUT;
use crate::node_canvas::model::{CanvasModel, PortRef, Side};
use crate::node_canvas::view::Transform;
use crate::*;
use operandi_core::stack_level::{self, MESH, RESULT, StackGraph};
use std::collections::BTreeSet;

/// The room kept between a step just added at the end and the right
/// column, in page units: its wire's.
const END_GAP: f32 = 40.;

/// The stack's end as the graph names it: what the `mesh` output stands
/// for inside the stack.
pub(super) fn end_port() -> PortRef {
    PortRef::new(RESULT, MESH, Side::Input)
}

/// Whether `p` is the inside of the stack's `mesh` output.
pub(super) fn is_output(p: &PortRef) -> bool {
    p.port == MESH_OUT && p.side == Side::Input
}

/// Takes the `result` node off the model; its wire runs into `out`. The
/// wire keeps its id, so it is picked, cut and given elbows as the others.
pub(super) fn into_output(model: &mut CanvasModel, out: &PortRef) {
    model.boxes.retain(|b| b.id.0 != RESULT);
    for w in model.wires.iter_mut().filter(|w| w.to.node.0 == RESULT) {
        w.to = out.clone();
    }
}

/// The nodes the end turns off: the steps past it, and the selections and
/// falloffs that feed only those.
pub(super) fn off_nodes(g: &StackGraph) -> BTreeSet<&str> {
    let past = g.nodes.iter().filter(|n| n.past_end);
    let mut off: BTreeSet<&str> = past.map(|n| n.key.as_str()).collect();
    if off.is_empty() {
        return off;
    }
    loop {
        let feeds_off = |key: &str| {
            let mut into = g.wires.iter().filter(|w| w.from == key).peekable();
            into.peek().is_some() && into.all(|w| off.contains(w.to.as_str()))
        };
        let more: Vec<&str> = g
            .nodes
            .iter()
            .filter(|n| matches!(n.role, "selection" | "falloff"))
            .map(|n| n.key.as_str())
            .filter(|k| !off.contains(k) && feeds_off(k))
            .collect();
        if more.is_empty() {
            return off;
        }
        off.extend(more);
    }
}

impl Operandi {
    /// A step just added at the end of the stack shown in its tab: the
    /// view moves just enough that the right column doesn't cover it. No
    /// node moves. `was` is the graph before.
    pub(super) fn stack_show_new_end(&mut self, was: &StackGraph, t: Transform) {
        let Ok(g) = stack_level::build(&self.editor, was.item) else {
            return;
        };
        let end = stack_level::end_node(&g);
        let Some(i) = g.nodes.iter().position(|n| n.key == end) else {
            return;
        };
        if was.node(end).is_some() {
            return;
        }
        let stack = &mut self.schematic.stack;
        let Some(limit) = stack.columns.as_ref().map(|c| c.outputs_left()) else {
            return;
        };
        let right = super::stack_canvas::places(&g)[i].x + box_size(&g.nodes[i])[0] + END_GAP;
        let over = t.to_screen(Pos2::new(right, 0.)).x - limit;
        if over > 0. {
            stack.shell.view.pan.x -= over;
        }
    }
}
