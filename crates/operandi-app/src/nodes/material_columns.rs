//! A Node Material level's ports in two columns at the canvas's edges
//! (NG-272), as inside a rig group and in a stack's tab: a group's inputs on
//! the left and its outputs on the right, or the material output at the
//! graph's top. They take the place of the level's own end nodes.
//!
//! A drawing only: core's level, its wires and every edit keep naming the
//! end nodes (`level:input`, `level:output`). `drawn` turns the model into
//! the one with columns, and `on_level` turns what the canvas reports back.
use crate::node_canvas::events::{CanvasEvent, WireDrop};
use crate::node_canvas::model::{CanvasModel, Port, PortDrag, PortRef, Side};
use crate::nodes::schematic_banks::{COLUMNS, columns_box, fit_room, frame_banks_for};
use operandi_core::material_graph::OUTPUT_KEY;
use operandi_core::nodes::graph_model::{Node, NodeRole};
use operandi_core::nodes::mtlx_graph::{GraphLevel, INPUT_KEY};
use std::collections::BTreeMap;

/// What the canvas calls a port of the left column and of the right one.
const LEFT: &str = "in:";
const RIGHT: &str = "out:";

/// The side `n`'s ports are on when it is one of the level's own ends: a
/// left one gives values, a right one takes them.
fn end_side(n: &Node) -> Option<Side> {
    match n.kind.as_str() {
        // A Blender-style graph's own end nodes.
        "NodeGroupInput" => Some(Side::Output),
        "NodeGroupOutput" | "ShaderNodeOutputMaterial" => Some(Side::Input),
        _ if n.role != NodeRole::Locked => None,
        _ if n.key.to_string() == INPUT_KEY => Some(Side::Output),
        _ => Some(Side::Input),
    }
}

/// Whether `n` is one of the level's own ends, drawn as a column. An
/// imported Blender graph with several outputs keeps them as nodes: one
/// port can't stand for two wires.
pub(crate) fn is_end(level: &GraphLevel, n: &Node) -> bool {
    let Some(side) = end_side(n) else {
        return false;
    };
    let nodes = level.graph.nodes.iter();
    side == Side::Output || nodes.filter(|n| end_side(n) == Some(side)).count() == 1
}

/// The column's port for port `name` of an end.
fn column_port(name: &str, side: Side) -> PortRef {
    let column = if side == Side::Output { LEFT } else { RIGHT };
    PortRef::new(COLUMNS, format!("{column}{name}"), side)
}

/// `p` as the level names it: a column's port is its end node's.
pub(crate) fn on_level(p: &PortRef) -> PortRef {
    if p.node.0 != COLUMNS {
        return p.clone();
    }
    let (key, column) = match p.side {
        Side::Output => (INPUT_KEY, LEFT),
        Side::Input => (OUTPUT_KEY, RIGHT),
    };
    let name = p.port.strip_prefix(column).unwrap_or(&p.port);
    PortRef::new(key, name, p.side)
}

/// The end node the left (`input`) or right column stands for.
pub(crate) fn end_key(input: bool) -> &'static str {
    if input { INPUT_KEY } else { OUTPUT_KEY }
}

/// `event` with the ports it names as the level names them.
pub(crate) fn event_on_level(event: CanvasEvent) -> CanvasEvent {
    match event {
        CanvasEvent::WireDropped { from, lifted, drop } => CanvasEvent::WireDropped {
            from: on_level(&from),
            lifted: lifted.as_ref().map(on_level),
            drop: match drop {
                WireDrop::Compatible { to } => WireDrop::Compatible { to: on_level(&to) },
                WireDrop::Incompatible { to } => WireDrop::Incompatible { to: on_level(&to) },
                other => other,
            },
        },
        other => other,
    }
}

/// Puts the columns on `model`, in place of the boxes of the level's ends.
pub(crate) fn draw(level: &GraphLevel, model: &mut CanvasModel) {
    let ends: BTreeMap<String, Side> = (level.graph.nodes.iter())
        .filter(|n| is_end(level, n))
        .filter_map(|n| Some((n.key.to_string(), end_side(n)?)))
        .collect();
    let moved = |p: &mut PortRef| {
        if ends.contains_key(&p.node.0) {
            *p = column_port(&p.port, p.side);
        }
    };
    let mut ports: Vec<Port> = Vec::new();
    model.boxes.retain_mut(|b| {
        for p in &mut b.ports {
            if let PortDrag::LiftWire { from } = &mut p.drag {
                moved(from);
            }
        }
        let Some(side) = ends.get(&b.id.0) else {
            return true;
        };
        for p in b.ports.drain(..).filter(|p| p.side == *side) {
            let name = column_port(&p.name, *side).port;
            // Several Group Input nodes give the same values.
            if ports.iter().all(|q| q.name != name) {
                // A part is named after its port: `amount.x`.
                let part = p.name.contains('.');
                let label = p.label.filter(|_| !part).unwrap_or(p.name);
                ports.push(Port {
                    name,
                    label: Some(label),
                    indent: 0.,
                    ..p
                });
            }
        }
        false
    });
    for w in &mut model.wires {
        moved(&mut w.from);
        moved(&mut w.to);
    }
    let names = |column: &str| -> Vec<String> {
        let own = ports.iter().filter(|p| p.name.starts_with(column));
        own.filter_map(|p| p.label.clone()).collect()
    };
    let (banks, busiest) = frame_banks_for(&[names(LEFT), names(RIGHT)], false);
    let room = fit_room(model.page_bounds(|_| true), &banks, busiest);
    // First, so it is drawn under everything.
    model.boxes.insert(0, columns_box(room, banks, ports));
}
