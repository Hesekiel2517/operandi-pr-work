//! The Topology tab (TOOLBOX-TOPOLOGY-CURVE TB-10/11): its form is
//! `assets/forms/toolbox.topology.json`. Its tool buttons are the same
//! tools as elsewhere with Constrain to Background switched on as part of
//! the button (TB-11); Pen and Topology Sketch also turn snapping on.
//! Topology Pen instead turns snapping off while it is up and gives both
//! back when it drops (TP-04, `topology_tab_pen`). `operandi.topology.tool <tool>` does that, then starts the
//! tool.
//!
//! Provisional (TB-Q1 in docs/SPECIFICATION_QUESTIONS.md): the constraint
//! and snapping stay on after the tool drops (the Settings section's
//! Constrain to Background button turns it off), and Grow Quads and
//! Subdivide don't project their results onto the background yet (TB-12).
use crate::*;

/// The tools a Topology button may start, by the line the button runs,
/// and whether it turns snapping on.
const TOOLS: &[(&str, bool)] = &[
    ("Topology Pen", false),
    ("tool.set prim.pen on", true),
    ("Sketch", true),
    ("Bridge", false),
    ("Element Move", false),
    ("Slide", false),
    ("Smooth", false),
    ("Edge Slice", false),
    ("Loop Slice", false),
    ("Add Loop", false),
    ("Contour", false),
];

fn topology_tool(rest: &str) -> Option<(&'static str, bool)> {
    let line = rest.trim().trim_matches('"');
    TOOLS
        .iter()
        .copied()
        .find(|(t, _)| t.eq_ignore_ascii_case(line))
}

impl Operandi {
    /// UIC-01/223: the wrapper's button lights from the tool it starts.
    pub(crate) fn topology_tool_lit(&self, rest: &str) -> bool {
        let Some((tool, _)) = topology_tool(rest) else {
            return false;
        };
        let line = match tool {
            "Topology Pen" => return self.topology_pen_open(),
            "Element Move" if self.topology_pen_open() => return false,
            "tool.set prim.pen on" => "Polygon Pen",
            _ => tool,
        };
        self.line_state(line).is_some_and(|state| state.on)
    }

    /// `operandi.topology.tool <line>`: background constraint on (when
    /// there is a background mesh to constrain to), snapping on for the
    /// drawing tools, then the tool itself.
    pub(crate) fn topology_tool_line(&mut self, rest: &str) {
        let Some((tool, snap)) = topology_tool(rest) else {
            self.status = format!(
                "operandi.topology.tool takes one of: {}",
                TOOLS.iter().map(|t| t.0).collect::<Vec<_>>().join(", ")
            );
            return;
        };
        if tool == "Topology Pen" {
            return self.topology_tab_pen();
        }
        if self.editor.background_constraint.is_none() {
            self.const_bg_set("on");
        }
        if snap && !self.snapping.enabled {
            self.toggle_snapping();
        }
        self.execute(tool);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topology_buttons_light_only_for_the_active_tool() {
        let buttons = [
            ("operandi.topology.tool \"Topology Pen\"", Mode::Polygon),
            (
                "operandi.topology.tool \"tool.set prim.pen on\"",
                Mode::Polygon,
            ),
            ("operandi.topology.tool \"Sketch\"", Mode::Polygon),
            ("operandi.topology.tool \"Bridge\"", Mode::Edge),
            ("operandi.topology.tool \"Element Move\"", Mode::Polygon),
            ("operandi.topology.tool \"Slide\"", Mode::Edge),
            ("operandi.topology.tool \"Smooth\"", Mode::Polygon),
            ("operandi.topology.tool \"Edge Slice\"", Mode::Edge),
            ("operandi.topology.tool \"Loop Slice\"", Mode::Edge),
            ("operandi.topology.tool \"Add Loop\"", Mode::Edge),
            ("operandi.topology.tool \"Contour\"", Mode::Polygon),
            ("Retopo Sketch", Mode::Polygon),
        ];
        for (line, mode) in buttons {
            let mut a = crate::tests::box_app();
            a.run(Command::Mode(mode));
            if mode == Mode::Edge {
                let edge = a.editor.scene.active().unwrap().mesh.edges()[0];
                a.editor.scene.selection.edges = vec![edge].into();
            }
            assert!(!a.line_state(line).unwrap().on, "{line} initially lit");
            a.execute(line);
            for (other, _) in buttons {
                assert_eq!(
                    a.line_state(other).unwrap().on,
                    other == line,
                    "{line} activated, checking {other}: {}",
                    a.status
                );
            }
            a.drop_draw();
            a.drop_utility();
            a.run(Command::Cancel);
            assert!(!a.line_state(line).unwrap().on, "{line} still lit");
        }
    }

    #[test]
    fn a_topology_button_turns_the_constraint_on_and_starts_its_tool() {
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        a.run(Command::Mode(Mode::Polygon));
        a.execute("operandi.topology.tool Sketch");
        assert!(a.editor.background_constraint.is_some(), "{}", a.status);
        assert!(a.snapping.enabled, "the drawing tools turn snapping on");
        assert!(!a.status.contains("Unknown"), "{}", a.status);
        a.execute("operandi.topology.tool Nope");
        assert!(a.status.contains("takes one of"));
    }
}
