//! Why a wire being drawn on the rig Schematic can't end on the port under
//! it (NG-34, NG-185): asked before the drop, so the wire turns red there,
//! and answered in the words the drop would give. `None` means the drop
//! may try; its command still has the last word.

use super::schematic_group_wire::{Closed, drop_lines, rig_wires};
use super::schematic_ui::connect_line;
use super::stack_frame_events;
use super::stack_frames::{Frame, in_frame, rig_end};
use crate::node_canvas::canvas::SAME_SIDE;
use crate::node_canvas::model::{PortRef, Side};
use operandi_core::Scene;
use operandi_core::rig_schematic::{self, Schematic};
use operandi_core::rigging::{composed_ports, graph_ports, wire_loops};
use operandi_core::schematic_layout::ADD;

/// Whether `line` makes a wire. When one is refused, the step it belongs to
/// is taken back whole: a port or a removed wire is no use without the new
/// wire. In other steps (deleting several wires) the other lines count.
pub(super) fn makes_wire(line: &str) -> bool {
    const MAKING: [&str; 4] = [
        "operandi.graph.connect",
        "operandi.kit.driverWire",
        "operandi.rig.linkAdd",
        "operandi.rig.modifierSet",
    ];
    line.split_whitespace()
        .next()
        .is_some_and(|c| MAKING.contains(&c))
}

/// What a wire on the shown page is judged by.
pub(super) struct RigWires<'a> {
    pub scene: &'a Scene,
    pub model: &'a Schematic,
    /// The page's unfolded Mesh Stacks.
    pub frames: &'a [Frame],
    /// The port a wire dragged out of a "+" menu starts at.
    pub menu: Option<&'a PortRef>,
    pub closed: Closed<'a>,
}

const PORT_HAS_SOURCE: &str = "A nodegraph port's own wire is made with the port";

impl RigWires<'_> {
    pub(super) fn refusal(&self, a: &PortRef, b: &PortRef) -> Option<String> {
        if let Some(why) = stack_frame_events::refusal(self.frames, self.menu, a, b) {
            return Some(why);
        }
        // The stack has judged a wire that touches its frame.
        let stacks = |p: &PortRef| in_frame(&p.node.0) || stack_frame_events::is_mesh(p);
        if stacks(a) || stacks(b) {
            return None;
        }
        let (a, b) = (rig_end(a), rig_end(b));
        let (out, inp) = match (a.side, b.side) {
            (Side::Output, Side::Input) => (a, b),
            (Side::Input, Side::Output) => (b, a),
            _ => return Some(SAME_SIDE.into()),
        };
        // A "+" opens its menu, which lists only what fits.
        if out.port == ADD || inp.port == ADD {
            return None;
        }
        if graph_ports::parse_key(&inp.node.0).is_some() {
            return Some(PORT_HAS_SOURCE.into());
        }
        if let Some((id, _)) = graph_ports::parse_key(&out.node.0) {
            let port = graph_ports::ports(self.scene).iter().find(|p| p.id == id)?;
            // An unbound port only records its inputs (NG-69).
            return (port.is_bound(self.model))
                .then(|| self.wire((&port.node, &port.channel), (&inp.node.0, &inp.port)))?;
        }
        match drop_lines(self.scene, self.model, (&out, &inp), self.closed) {
            Some(Err(why)) => Some(why),
            Some(Ok(_)) => rig_wires(self.scene, self.model, (&out, &inp), self.closed)
                .iter()
                .find_map(|(from, to)| {
                    wire_loops::refusal(self.scene, from.split_once('|')?, to.split_once('|')?)
                }),
            None => self.wire((&out.node.0, &out.port), (&inp.node.0, &inp.port)),
        }
    }

    /// Why output `from` can't be wired straight into input `to`.
    fn wire(&self, from: (&str, &str), to: (&str, &str)) -> Option<String> {
        if let Err(why) = connect_line(self.model, from.0, from.1, to.0, to.1) {
            return Some(why);
        }
        // A whole wire to a node on another page blocks its parts too.
        let rig = rig_schematic::build(self.scene);
        composed_ports::blocked(&rig, from.0, from.1, true)
            .or_else(|| composed_ports::blocked(&rig, to.0, to.1, false))
            .or_else(|| wire_loops::refusal(self.scene, from, to))
    }
}
