//! Deleting a value wire into a Mesh Stack step (NG-288c, Sylvain's QA,
//! 2026-12-25). Outside a stack's frame the wire is a rig link: deleting
//! or cutting it removes the link and both its ports stay, mapped. Inside
//! the frame, the stretch from the frame's bank to the step stands for the
//! step's value port: deleting or cutting it unmaps the value, which takes
//! the step's port, the frame's port and the link away.

use operandi_core::Scene;
use operandi_core::rig_schematic::Wire;
use operandi_core::rigging::rig_node_maps::map_of;
use operandi_core::stack_values;

use super::schematic_ui::WireSelection;

/// The lines that keep the ports of the rig wires `keys` once they're
/// unwired, for those that touch a step value: each item end is mapped
/// on its node (the driven value as an input, the driver as an output)
/// unless it already is.
pub(super) fn keep_ports(scene: &Scene, wires: &[Wire], keys: &[WireSelection]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (piece, port) in keys {
        let Some(w) = wires
            .iter()
            .find(|w| w.piece == *piece && (w.to_port == *port || w.from_port == *port))
        else {
            continue;
        };
        let touches = [&w.from_port, &w.to_port]
            .iter()
            .any(|p| stack_values::split(p).is_some());
        if !touches {
            continue;
        }
        for (node, channel, side) in [
            (&w.from, &w.from_port, "output"),
            (&w.to, &w.to_port, "input"),
        ] {
            let Some(item) = node
                .strip_prefix("item:")
                .and_then(|i| i.parse::<u64>().ok())
            else {
                continue;
            };
            let mapped = map_of(scene, item).is_some_and(|m| {
                let list = if side == "input" {
                    &m.inputs
                } else {
                    &m.outputs
                };
                list.contains(channel)
            });
            let line = format!("operandi.graph.map node:item:{item} channel:{channel} as:{side}");
            if !mapped && !out.contains(&line) {
                out.push(line);
            }
        }
    }
    out
}

/// The line deleting a frame's value stretch `id` (`bank/in:op5.count`)
/// runs on stack level `level`: the value unmapped, with its links.
pub(super) fn bank_unmap(level: &str, id: &str) -> Option<String> {
    let name = id.strip_prefix("bank/")?;
    // The value's other side stays (NG-17b).
    let (channel, side) = match name.split_once(':') {
        Some(("in", c)) => (c, " side:input"),
        Some((_, c)) => (c, " side:output"),
        None => (name, ""),
    };
    let (op, key) = stack_values::split(channel)?;
    Some(format!(
        "operandi.graph.map level:{level} node:op:{op} channel:{key} as:none{side}"
    ))
}
