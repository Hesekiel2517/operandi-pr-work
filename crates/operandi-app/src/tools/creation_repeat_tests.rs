//! Middle-click repeat for the geometry creation tools (middle-click repeat
//! spec v1, MR-01..07; `viewport/creation_repeat.rs`): a middle press keeps
//! the step and makes another with the same values on what it left
//! selected; a drag shapes the new step; each repeat is one undo step.
use crate::tools::drag_anywhere_tests::{Rig, TWO, bevel_handle, counts};
use crate::viewport::creation_repeat::NOTHING_TO_REPEAT;
use crate::*;

impl Rig {
    /// A plain middle-button drag (a click when `by` is zero).
    fn middle_drag(&mut self, from: Pos2, by: Vec2) {
        let middle = |pos, pressed| Event::PointerButton {
            pos,
            pressed,
            modifiers: Modifiers::NONE,
            button: PointerButton::Middle,
        };
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![middle(from, true)]);
        for step in 1..=4 {
            self.frame(vec![Event::PointerMoved(from + by * (step as f32 / 4.))]);
        }
        self.frame(vec![middle(from + by, false)]);
    }
    /// A middle click away from the mesh and the handles.
    fn middle_click(&mut self) {
        let corner = self.corner();
        self.middle_drag(corner, vec2(0., 0.));
    }
    /// Bevel on, with face 4 bevelled by an Inset drag and a Shift.
    fn pulled_bevel(&mut self) -> Parameters {
        self.activate(Tool::Bevel);
        let (at, dir) = bevel_handle(self, 1);
        self.drag(at, dir * -20.);
        let mut p = self.params();
        p.shift = 0.2;
        self.a.run(Command::ConfigureBevel(p));
        self.frame(vec![]);
        assert_eq!(counts(self), ONE_BEVEL, "{}", self.a.status);
        self.params()
    }
    /// `tool` on, with one step made from `set`'s values (as typing them).
    fn stepped(&mut self, tool: Tool, set: fn(&mut Parameters)) -> Parameters {
        self.activate(tool);
        let mut p = self.params();
        set(&mut p);
        assert!(
            self.a.run_ok(Command::Preview(p)),
            "{tool:?}: {}",
            self.a.status
        );
        self.frame(vec![]);
        self.params()
    }
}

/// One bevel on the grid's middle quad (as `drag_anywhere_tests::ONE`).
const ONE_BEVEL: (usize, usize) = (20, 13);

// ---- Polygon Bevel (Jason, 2026-12-02: repeat, then drag the Shift) ----

/// A middle click keeps the bevel and starts a second step with the same
/// Shift and Inset, shown at once.
#[test]
fn bevel_middle_click_repeats_the_bevel() {
    let mut rig = Rig::new(Mode::Polygon);
    let first = rig.pulled_bevel();
    rig.middle_click();
    assert_eq!(counts(&rig), TWO, "{}", rig.a.status);
    let second = rig.params();
    assert_eq!((second.shift, second.inset), (first.shift, first.inset));
    assert_eq!(rig.tool(), Some(Tool::Bevel));
    assert!(rig.a.navigation.is_none(), "the release ended the gesture");
}

/// A middle drag changes only the new step's Shift, along the normal.
#[test]
fn bevel_middle_drag_changes_the_repeat_shift() {
    let mut rig = Rig::new(Mode::Polygon);
    // The Front view looks straight down the grid's normal; Perspective
    // shows the Shift arrow side-on enough to drag along it.
    rig.a.camera.view = View::Perspective;
    rig.frame(vec![]);
    let first = rig.pulled_bevel();
    let (_, dir) = bevel_handle(&rig, 0);
    let corner = rig.corner();
    rig.middle_drag(corner, dir * 40.);
    assert_eq!(counts(&rig), TWO, "{}", rig.a.status);
    let second = rig.params();
    assert!(
        second.shift > first.shift,
        "{} {}",
        second.shift,
        first.shift
    );
    assert_eq!(second.inset, first.inset);
}

/// MR-06: with nothing pulled yet a middle click changes nothing and says
/// why.
#[test]
fn bevel_middle_click_with_nothing_pulled_does_nothing() {
    let mut rig = Rig::new(Mode::Polygon);
    rig.activate(Tool::Bevel);
    rig.middle_click();
    assert_eq!(counts(&rig), (16, 9));
    assert_eq!(rig.a.status, NOTHING_TO_REPEAT);
    assert_eq!((rig.params().shift, rig.params().inset), (0., 0.));
}

/// DT-06 (measured): with nothing pulled yet a middle drag acts as a left
/// drag: the same values, one bevel.
#[test]
fn dt06_bevel_middle_drag_with_nothing_pulled_acts_as_a_left_drag() {
    let mut left = Rig::new(Mode::Polygon);
    left.activate(Tool::Bevel);
    let corner = left.corner();
    left.drag(corner, vec2(0., -40.));
    let mut rig = Rig::new(Mode::Polygon);
    rig.activate(Tool::Bevel);
    rig.middle_drag(corner, vec2(0., -40.));
    assert!(rig.params().shift > 0., "{}", rig.a.status);
    assert_eq!(
        (rig.params().shift, rig.params().inset),
        (left.params().shift, left.params().inset)
    );
    assert_eq!(counts(&rig), counts(&left));
}

/// DT-06 (measured): a fresh Polygon Extrude's middle drag extrudes like
/// a left drag off the gizmo: 1:1 with the pointer in the view plane.
#[test]
fn dt06_extrude_middle_drag_with_nothing_made_acts_as_a_left_drag() {
    let mut rig = Rig::new(Mode::Polygon);
    rig.activate(Tool::Extrude);
    let before = counts(&rig);
    let corner = rig.corner();
    rig.middle_drag(corner, vec2(100., 0.));
    assert_ne!(counts(&rig), before, "{}", rig.a.status);
    let r = rig.a.viewport_rect;
    let per_px = rig.a.camera.distance / (r.height() as f64 * 0.9);
    let x = rig.params().extent.x;
    assert!((x - 100. * per_px).abs() < 1e-6, "{x} vs {}", 100. * per_px);
}

/// DT-05 (measured): a fresh Edge Bevel's middle drag of 100 px right
/// takes Depth from 100 % to 132 %, at the lowest Segments, and makes no
/// geometry (Width is still 0).
#[test]
fn dt05_edge_bevel_middle_drag_changes_depth_at_any_segments() {
    let mut rig = Rig::new(Mode::Edge);
    rig.activate(Tool::EdgeBevel);
    let before = counts(&rig);
    assert_eq!(rig.params().chamfer.segments, 1);
    assert_eq!(rig.params().chamfer.depth, 100.);
    let corner = rig.corner();
    rig.middle_drag(corner, vec2(100., 0.));
    let depth = rig.params().chamfer.depth;
    assert!((depth - 132.).abs() < 1e-9, "{depth}: {}", rig.a.status);
    assert_eq!(rig.params().chamfer.segments, 1);
    assert_eq!(counts(&rig), before);
}

/// DT-05: Square ignores Depth at every Segments, so the drag still
/// refuses there.
#[test]
fn dt05_square_edge_bevel_still_refuses_depth() {
    let mut rig = Rig::new(Mode::Edge);
    rig.activate(Tool::EdgeBevel);
    let mut p = rig.params();
    p.edge_bevel.shape = operandi_core::EdgeBevelShape::Square;
    assert!(rig.a.run_ok(Command::Preview(p)), "{}", rig.a.status);
    rig.frame(vec![]);
    let corner = rig.corner();
    rig.middle_drag(corner, vec2(100., 0.));
    assert_eq!(rig.params().chamfer.depth, 100.);
}

/// One Undo after the middle drag takes back the new step only, as after
/// a Shift+drag.
#[test]
fn bevel_middle_drag_is_one_undo_step() {
    let mut rig = Rig::new(Mode::Polygon);
    let first = rig.pulled_bevel();
    let corner = rig.corner();
    rig.middle_drag(corner, vec2(0., -40.));
    assert_eq!(counts(&rig), TWO, "{}", rig.a.status);
    rig.a.run(Command::Undo);
    assert_eq!(counts(&rig), ONE_BEVEL, "{}", rig.a.status);
    assert_eq!(
        (rig.params().shift, rig.params().inset),
        (first.shift, first.inset)
    );
    assert_eq!(rig.tool(), Some(Tool::Bevel));
}

// ---- The other creation tools (MR-02) ----

/// One case: the tool, the mode it starts in (the rig's selection for
/// that mode) and the values of its first step.
struct Case {
    tool: Tool,
    mode: Mode,
    set: fn(&mut Parameters),
    /// The values that must carry over to the repeat.
    same: fn(&Parameters) -> Vec<f64>,
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            tool: Tool::Inset,
            mode: Mode::Polygon,
            set: |p| p.inset = 0.1,
            same: |p| vec![p.inset],
        },
        Case {
            tool: Tool::Shift,
            mode: Mode::Polygon,
            set: |p| p.shift = 0.2,
            same: |p| vec![p.shift],
        },
        Case {
            tool: Tool::SmartInset,
            mode: Mode::Polygon,
            set: |p| p.smart_inset.offset = 0.1,
            same: |p| vec![p.smart_inset.offset],
        },
        Case {
            tool: Tool::EdgeExtrude,
            mode: Mode::Edge,
            set: |p| {
                p.shift = 0.2;
                p.inset = 0.1;
            },
            same: |p| vec![p.shift, p.inset],
        },
        Case {
            tool: Tool::VertexBevel,
            mode: Mode::Vertex,
            set: |p| p.inset = 0.2,
            same: |p| vec![p.inset],
        },
        Case {
            tool: Tool::VertexExtrude,
            mode: Mode::Vertex,
            set: |p| {
                p.shift = 0.2;
                p.inset = 0.1;
            },
            same: |p| vec![p.shift, p.inset],
        },
    ]
}

/// MR-03/05: a middle click keeps the step and makes another with the same
/// values on what it left selected; the tool stays on.
#[test]
fn a_middle_click_repeats_each_creation_tool() {
    for case in cases() {
        let mut rig = Rig::new(case.mode);
        let first = rig.stepped(case.tool, case.set);
        let one = counts(&rig);
        rig.middle_click();
        let tool = case.tool;
        assert!(counts(&rig).0 > one.0, "{tool:?}: {}", rig.a.status);
        assert_eq!((case.same)(&rig.params()), (case.same)(&first), "{tool:?}");
        assert_eq!(rig.tool(), Some(tool), "{tool:?}");
        // A second click stacks a third.
        let two = counts(&rig);
        rig.middle_click();
        assert!(counts(&rig).0 > two.0, "{tool:?}: {}", rig.a.status);
    }
}

/// MR-03: each repeat is its own undo step, and Undo keeps the tool on.
#[test]
fn undo_takes_back_one_repeat() {
    for case in cases() {
        let mut rig = Rig::new(case.mode);
        rig.stepped(case.tool, case.set);
        let one = counts(&rig);
        rig.middle_click();
        let tool = case.tool;
        assert_ne!(counts(&rig), one, "{tool:?}: {}", rig.a.status);
        rig.a.run(Command::Undo);
        rig.frame(vec![]);
        assert_eq!(counts(&rig), one, "{tool:?}: {}", rig.a.status);
    }
}

/// MR-06 (provisional MR-Q3): a fresh tool with nothing made yet repeats
/// nothing and says why.
#[test]
fn nothing_made_yet_repeats_nothing() {
    for case in cases() {
        let mut rig = Rig::new(case.mode);
        rig.activate(case.tool);
        let before = counts(&rig);
        rig.middle_click();
        let tool = case.tool;
        assert_eq!(counts(&rig), before, "{tool:?}");
        assert_eq!(rig.a.status, NOTHING_TO_REPEAT, "{tool:?}");
        assert_eq!(rig.tool(), Some(tool), "{tool:?}");
    }
}

/// A 1 m cube with one top edge selected (MR-03a's case).
fn box_with_top_edge(rig: &mut Rig) {
    let m = operandi_core::cube_geometry(DVec3::ZERO, DVec3::ONE).unwrap();
    let top = |v: u32| m.vertices[v as usize].y > 0.;
    let edge = m
        .edges()
        .into_iter()
        .find(|&(a, b)| {
            top(a) && top(b) && (m.vertices[a as usize].z - m.vertices[b as usize].z).abs() < 1e-9
        })
        .unwrap();
    rig.a.editor.scene.active_mut().unwrap().mesh = m.into();
    rig.a.editor.scene.selection.edges = vec![edge];
}

/// MR-03a (measured): on a box edge, the repeat bevels the whole strip
/// the first bevel selected, its end rungs included: 10 points / 7
/// polygons, then 14 / 11 with all 12 new strip edges selected. A Width
/// over half a rung's length works too.
#[test]
fn edge_bevel_repeats_on_the_whole_strip() {
    for width in [0.1, 0.3] {
        let mut rig = Rig::new(Mode::Edge);
        box_with_top_edge(&mut rig);
        rig.stepped(
            Tool::EdgeBevel,
            if width == 0.1 {
                |p: &mut Parameters| p.chamfer.offset = 0.1
            } else {
                |p: &mut Parameters| p.chamfer.offset = 0.3
            },
        );
        assert_eq!(counts(&rig), (10, 7), "{}", rig.a.status);
        assert_eq!(rig.a.editor.scene.selection.edges.len(), 4);
        rig.middle_click();
        assert_eq!(counts(&rig), (14, 11), "{width}: {}", rig.a.status);
        assert_eq!(rig.a.editor.scene.selection.edges.len(), 12, "{width}");
        assert_eq!(rig.params().chamfer.offset, width);
    }
}

/// MR-04: after a repeat, Edge Bevel's middle drag drives its middle row
/// (Depth) on the new bevel; the Width carries over. (Depth needs more
/// than one row, so with this one-row bevel the field says so.)
#[test]
fn edge_bevel_middle_drag_drives_the_repeat_s_depth() {
    let mut rig = Rig::new(Mode::Edge);
    box_with_top_edge(&mut rig);
    let first = rig.stepped(Tool::EdgeBevel, |p| p.chamfer.offset = 0.1);
    let corner = rig.corner();
    rig.middle_drag(corner, vec2(-60., 0.));
    assert_eq!(counts(&rig), (14, 11), "{}", rig.a.status);
    assert_eq!(rig.params().chamfer.offset, first.chamfer.offset);
    assert!(rig.a.status.starts_with("Depth"), "{}", rig.a.status);
}

/// On the flat grid's middle edge a one-row Edge Bevel's strip can't be
/// bevelled again at the same Width (its short end edges would close to
/// nothing), so the repeat is refused: nothing changes, the status line
/// says why, and the tool stays. (With 3 rows it used to be refused too,
/// while Edge Bevel's Loop Slide was on; since its removal, 2026-12-03,
/// the bevel pushes the points in its way aside and the repeat works.)
#[test]
fn a_refused_edge_bevel_repeat_changes_nothing() {
    let mut rig = Rig::new(Mode::Edge);
    rig.stepped(Tool::EdgeBevel, |p| {
        p.chamfer.offset = 0.04;
        p.chamfer.segments = 1;
    });
    let one = counts(&rig);
    let mesh = rig.a.editor.scene.active().unwrap().mesh.clone();
    rig.middle_click();
    assert_eq!(rig.a.editor.scene.active().unwrap().mesh, mesh);
    assert!(rig.a.status.starts_with("Edge Bevel"), "{}", rig.a.status);
    assert_eq!(rig.tool(), Some(Tool::EdgeBevel));
    assert_eq!(counts(&rig), one, "{}", rig.a.status);
}

/// MR-04 (provisional MR-Q1): Inset's middle drag drives what its left
/// drag does (Inset, sideways), from the repeated value.
#[test]
fn inset_middle_drag_shapes_the_repeat_from_its_values() {
    let mut rig = Rig::new(Mode::Polygon);
    let first = rig.stepped(Tool::Inset, |p| p.inset = 0.1);
    let corner = rig.corner();
    rig.middle_drag(corner, vec2(-30., 0.));
    let second = rig.params();
    assert_ne!(second.inset, first.inset, "{}", rig.a.status);
    assert_ne!(second.inset, 0., "the drag starts from the repeat");
}

/// MR-03a (Jason chose the reference's way, 2026-12-02): Edge Chamfer
/// selects nothing after a step, so its repeat chamfers every edge of the
/// mesh, like Edge Bevel with nothing selected; again on the next click.
#[test]
fn edge_chamfer_repeat_chamfers_every_edge() {
    let mut rig = Rig::new(Mode::Edge);
    box_with_top_edge(&mut rig);
    rig.stepped(Tool::EdgeChamfer, |p| p.chamfer.offset = 0.1);
    assert_eq!(counts(&rig), (10, 7), "{}", rig.a.status);
    assert!(rig.a.editor.scene.selection.edges.is_empty());
    rig.middle_click();
    assert_eq!(counts(&rig), (30, 32), "{}", rig.a.status);
    // The reference's third step makes 120 / 122. Ours stops at the 0.1
    // chamfer edges, which the same Width would pass (MR-Q6): the repeat
    // is refused and nothing changes.
    rig.middle_click();
    assert_eq!(counts(&rig), (30, 32), "{}", rig.a.status);
    assert!(
        rig.a.status.contains("reaches the far end"),
        "{}",
        rig.a.status
    );
    assert_eq!(rig.tool(), Some(Tool::EdgeChamfer));
    // One Undo takes back the one repeat that was made.
    rig.a.run(Command::Undo);
    rig.frame(vec![]);
    assert_eq!(counts(&rig), (10, 7), "{}", rig.a.status);
}

/// Edge Extend repeats from the edges it made, with the same offset.
#[test]
fn edge_extend_middle_click_extends_again() {
    let mut rig = Rig::new(Mode::Edge);
    rig.a.editor.scene.selection.edges = vec![(0, 1)];
    let first = rig.stepped(Tool::EdgeExtend, |p| p.delta = DVec3::new(0., -0.5, 0.));
    let one = counts(&rig);
    rig.middle_click();
    assert!(counts(&rig).0 > one.0, "{}", rig.a.status);
    assert_eq!(rig.params().delta, first.delta);
}

/// Extrude repeats from its moved caps with the same distance.
#[test]
fn extrude_middle_click_extrudes_again() {
    let mut rig = Rig::new(Mode::Polygon);
    let first = rig.stepped(Tool::Extrude, |p| p.extent = DVec3::new(0., 0., 0.3));
    let one = counts(&rig);
    assert_ne!(one, (16, 9), "{}", rig.a.status);
    rig.middle_click();
    assert!(counts(&rig).0 > one.0, "{}", rig.a.status);
    assert_eq!(rig.params().extent, first.extent);
}

/// Smooth Shift keeps its own middle click, which already repeats it.
#[test]
fn smooth_shift_keeps_its_own_middle_click() {
    let mut rig = Rig::new(Mode::Polygon);
    rig.activate(Tool::SmoothShift);
    assert!(
        !rig.a
            .creation_repeat_applies(PointerButton::Middle, Modifiers::NONE)
    );
}
