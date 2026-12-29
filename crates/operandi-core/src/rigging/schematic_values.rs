//! Live values on the Schematic (node graph 1.8, NG-137): what a port
//! carries at the current frame, for the hover tooltip and for the Show
//! values labels; and `operandi.graph.showValues`, the per-page toggle.

use serde_json::{Map, Value};

use crate::Editor;
use crate::animation::ChannelKey;
use crate::rig_schematic::Wire;
use crate::rigging::schematic_pages;

type Args = Map<String, Value>;

/// `operandi.graph.showValues`: shows or hides the live value beside
/// every connected port of the page's compact nodes; one undo step, a
/// layout flag on the page, never a change to the rig.
pub fn run(e: &mut Editor, _: &str, a: &Args) -> Result<Option<crate::Command>, String> {
    let ws = schematic_pages::workspace_arg(e, a)?;
    let now = shows_values(&e.scene, ws);
    let on = match a.get("on").and_then(Value::as_str).unwrap_or("toggle") {
        "true" => true,
        "false" => false,
        "toggle" => !now,
        other => return Err(format!("on is true, false or toggle, not \"{other}\"")),
    };
    let label = if on { "Show Values" } else { "Hide Values" };
    e.anim_step(label, |e| {
        let w = schematic_pages::workspace_mut(&mut e.scene, ws);
        let changed = w.show_values != on;
        w.show_values = on;
        Ok(changed)
    })?;
    Ok(None)
}

/// Whether workspace `ws` shows values.
pub fn shows_values(scene: &crate::Scene, ws: u64) -> bool {
    scene
        .animation
        .rig
        .workspaces
        .iter()
        .any(|w| w.id == ws && w.show_values)
}

/// The channel a node's port stands for: an item's (`item:<id>`), or a
/// modifier's own output.
fn item_channel(node: &str, port: &str, output: bool) -> Option<ChannelKey> {
    let id = match node.strip_prefix("piece:") {
        Some(id) if output => id,
        Some(_) => return None,
        None => node.strip_prefix("item:")?,
    };
    Some(ChannelKey::new(id.parse().ok()?, port))
}

/// The live value at a port in `posed` (the scene with the rig applied
/// at the current frame). An item's port is its channel; another node's
/// port (a rig piece's) shows the item channel at the other end of its
/// wire: what feeds an input, or what an output drives. A modifier's
/// output is its own (`rig::OUT`). `None` when there's no number to show
/// (a matrix).
pub fn port_value(
    posed: &crate::Scene,
    wires: &[Wire],
    node: &str,
    port: &str,
    output: bool,
) -> Option<f64> {
    if let Some(key) = item_channel(node, port, output)
        && let Some(v) = crate::animation::read(posed, &key).filter(|v| v.is_finite())
    {
        return Some(v);
    }
    let far = wires.iter().find_map(|w| {
        if output && w.from == node && w.from_port == port {
            item_channel(&w.to, &w.to_port, false)
        } else if !output && w.to == node && w.to_port == port {
            item_channel(&w.from, &w.from_port, true)
        } else {
            None
        }
    })?;
    crate::animation::read(posed, &far).filter(|v| v.is_finite())
}

/// A value as a short label: three decimals at most, no trailing zeros,
/// whole numbers past a thousand.
pub fn format_value(v: f64) -> String {
    if v.abs() >= 1000. {
        return format!("{v:.0}");
    }
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}
