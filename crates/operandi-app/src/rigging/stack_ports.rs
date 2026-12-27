//! Value ports on a Mesh Stack graph (node graph plan 4.10 and 6.1;
//! NG-288b..288d). A step node has **+ IN** and **+ OUT**, an item node
//! **+ OUT** only; each opens the rig's channel menu, scoped to the step's
//! values or the item's channels, and maps the picked one
//! (`operandi.graph.map level:stack:<mesh> …`). A wire let go on a "+"
//! opens the same menu and wires the picked value. The ✕ beside an
//! unwired value port unmaps it. Every gesture is one undo step.

use super::schematic_channel_pick::{ChannelPick, StackScope};
use crate::node_canvas::geometry::Hits;
use crate::node_canvas::model::{CanvasModel, Port, PortDrag, PortRef, Side};
use crate::*;
use operandi_core::rigging::rig_node_maps;
use operandi_core::schematic_layout::ADD;
use operandi_core::stack_level::{StackGraph, StackNode};
use operandi_core::stack_values;

/// Which sides of `n` have a "+": a step both, an item its output only
/// (an item gives values, NG-288d).
fn add_sides(n: &StackNode) -> &'static [Side] {
    match n.role {
        "step" => &[Side::Input, Side::Output],
        "item" => &[Side::Output],
        _ => &[],
    }
}

/// The node's "+" buttons, placed by the canvas as on a rig node
/// (NG-115).
pub(super) fn add_ports(n: &StackNode) -> Vec<Port> {
    add_sides(n)
        .iter()
        .map(|&side| Port {
            name: ADD.to_owned(),
            side,
            label: Some(if side == Side::Input { "IN" } else { "OUT" }.to_owned()),
            drag: PortDrag::Hold,
            button: true,
            declared: false,
            ..Port::default()
        })
        .collect()
}

/// Whether a value port can be removed with its ✕: a mapped one with no
/// wire (a wired value shows by its wire, NG-128b).
pub(super) fn removable(g: &StackGraph, n: &StackNode, port: &str, side: Side) -> bool {
    let list = if side == Side::Input {
        &n.inputs
    } else {
        &n.outputs
    };
    let value = list
        .iter()
        .any(|p| p.name == port && stack_values::is_value(p));
    let wired = g.wires.iter().any(|w| {
        if side == Side::Input {
            w.to == n.key && w.to_port == port
        } else {
            w.from == n.key && w.from_port == port
        }
    });
    value && !wired
}

/// Takes the ✕ off value ports the rig wires somewhere this graph doesn't
/// show, such as a step's value driving a locator: unmapping one deletes
/// its wires, and nobody should lose a wire they can't see. Both sides
/// count: `as:none` takes the wires into the value and out of it.
pub(super) fn keep_wired(scene: &Scene, g: &StackGraph, model: &mut CanvasModel) {
    let removable = |p: &Port| p.removable;
    if !model.boxes.iter().any(|b| b.ports.iter().any(removable)) {
        return;
    }
    let rig = operandi_core::rig_schematic::build(scene);
    for b in &mut model.boxes {
        let Some(n) = g.node(&b.id.0) else { continue };
        for p in b.ports.iter_mut().filter(|p| p.removable) {
            p.removable = stack_values::port_channel(g, n, &p.name).is_none_or(|(item, c)| {
                [true, false]
                    .into_iter()
                    .all(|input| !rig_node_maps::is_wired(&rig, item, &c, input))
            });
        }
    }
}

/// The menu for `node`'s side on mesh `mesh`'s level: the item whose
/// channels it lists, and the scope that maps them.
fn scope(g: &StackGraph, node: &StackNode, input: bool) -> Option<(u64, StackScope, Vec<String>)> {
    let level = operandi_core::stack_level::address(g.item);
    let taken = |n: &StackNode| {
        if input { &n.inputs } else { &n.outputs }
            .iter()
            .filter(|p| stack_values::is_value(p))
            .map(|p| p.name.clone())
            .collect::<Vec<_>>()
    };
    if let Some(op) = node
        .key
        .strip_prefix("op:")
        .and_then(|i| i.parse::<u64>().ok())
    {
        let s = StackScope {
            level,
            node: node.key.clone(),
            prefix: Some(format!("op{op}.")),
        };
        return Some((g.item, s, taken(node)));
    }
    let item = node.key.strip_prefix("item:")?.parse::<u64>().ok()?;
    let s = StackScope {
        level,
        node: node.key.clone(),
        prefix: None,
    };
    Some((item, s, taken(node)))
}

fn pick(g: &StackGraph, port: &PortRef, line: Option<String>, at: Pos2) -> Option<ChannelPick> {
    let node = g.node(&port.node.0)?;
    let input = port.side == Side::Input;
    let (item, stack, taken) = scope(g, node, input)?;
    Some(ChannelPick {
        item,
        input,
        line,
        wire: None,
        taken,
        matrix: false,
        at,
        search: String::new(),
        held: false,
        stack: Some(stack),
    })
}

impl Operandi {
    /// A click on a stack node's "+" opens its channel menu with no wire
    /// (NG-288c). Returns whether it did, or the menu is open.
    pub(super) fn stack_add_clicked(&mut self, g: &StackGraph, hits: &Hits, at: Pos2) -> bool {
        if self.schematic.pick.is_some() {
            return true;
        }
        let Some(port) = hits.port.as_ref().filter(|p| p.port == ADD) else {
            return false;
        };
        self.schematic.pick = pick(g, port, None, at);
        self.schematic.pick.is_some()
    }

    /// A press on a "+" opens the menu at once, the button held: letting
    /// go over a row picks it (as on the rig, NG-178).
    pub(super) fn stack_add_pressed(
        &mut self,
        g: &StackGraph,
        shown: &crate::node_canvas::canvas::CanvasOutput,
    ) {
        let pressed = shown.response.ctx.input(|i| {
            i.pointer
                .primary_pressed()
                .then(|| i.pointer.press_origin())
                .flatten()
        });
        let Some(at) = pressed.filter(|p| shown.response.rect.contains(*p)) else {
            return;
        };
        if self.schematic.pick.is_none()
            && self.stack_add_clicked(g, &shown.hover, at)
            && let Some(pick) = &mut self.schematic.pick
        {
            pick.held = true;
        }
    }

    /// A wire let go on a "+": the menu opens and wires the picked value
    /// (NG-288c). Returns whether the drop was on a "+".
    pub(super) fn stack_add_dropped(
        &mut self,
        g: &StackGraph,
        level: &str,
        from: &PortRef,
        to: &PortRef,
    ) -> bool {
        let (plus, other) = if to.port == ADD {
            (to, from)
        } else if from.port == ADD {
            (from, to)
        } else {
            return false;
        };
        // The wire runs from an output into an input, whichever end the
        // drag started at.
        let end = |p: &PortRef, port: &str| format!("{}.{port}", p.node.0);
        let line = if plus.side == Side::Input {
            format!(
                "operandi.graph.connect level:{level} from:{} to:{}",
                end(other, &other.port),
                end(plus, "{}")
            )
        } else {
            format!(
                "operandi.graph.connect level:{level} from:{} to:{}",
                end(plus, "{}"),
                end(other, &other.port)
            )
        };
        let at = self.schematic.stack.pointer;
        self.schematic.pick = pick(g, plus, Some(line), at);
        true
    }

    /// The ✕ beside an unwired value port: unmapped, one undo step.
    pub(super) fn stack_remove_port(level: &str, port: &PortRef) -> String {
        format!(
            "operandi.graph.map level:{level} node:{} channel:{{{}}} as:none",
            port.node.0, port.port
        )
    }

    /// Draws the open channel menu on a stack level; a pick returns its
    /// line.
    pub(super) fn stack_channel_menu(&mut self, ui: &Ui) -> Vec<String> {
        let mut lines = Vec::new();
        if self.schematic.pick.is_some() {
            let none = operandi_core::rig_schematic::Schematic::default();
            self.schematic_channel_menu(ui, &none, &mut lines);
        }
        lines
    }
}
