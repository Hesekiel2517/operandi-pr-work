//! UIC-307: the Select menu's operations, Convert, Lock, Hide and Center
//! Selected run with a tool on. Each line is tried with Move dragged on a
//! box's top polygon: it must not ask for the tool to be dropped, the
//! menu must not grey it, and undoing everything afterwards must give
//! back the scene exactly (nothing recorded the tool's preview).
use crate::*;
use glam::DVec3;

/// Every menu line that answers through `selection_state`, and Center
/// Selected, which waits the same way.
const LINES: &[&str] = &[
    "Select All",
    "Invert",
    "Connected",
    "Invert Connected",
    "Grow",
    "Shrink",
    "Close Loop",
    "Loop",
    "Next Loop",
    "Previous Loop",
    "Ring",
    "Select More",
    "Select Less",
    "Convert to Vertices",
    "Boundary",
    "Select Between",
    SYMMETRICAL,
    "Convert to Edges",
    "Convert to Polygons",
    "Lock Selected",
    "Lock Unselected",
    "Lock Invert",
    "Unlock",
    "Hide Selected",
    "Hide Unselected",
    "Hide Invert",
    "Unhide",
    "vert.center all",
    "vert.center y",
];

/// Needs Symmetry on to be lit at all.
const SYMMETRICAL: &str = "Select Symmetrical";

/// The box in Polygon mode, its top selected, Move on and dragged; with
/// X Symmetry on when asked.
fn dragged(symmetry: bool) -> (Operandi, operandi_core::Scene) {
    let mut a = crate::tests::box_app();
    a.editor.symmetry.axis = symmetry.then_some(0);
    a.run(Command::Mode(Mode::Polygon));
    let mesh = a.editor.scene.active().unwrap().mesh.clone();
    let top = (0..mesh.faces.len())
        .find(|&f| mesh.normal(f).dot(DVec3::Y) > 0.9)
        .unwrap() as u32;
    a.editor.scene.selection.faces = vec![top].into();
    a.editor.history.undo.clear();
    let start = a.editor.scene.clone();
    a.activate(Tool::Move);
    let mut p = a.editor.session.live.as_ref().unwrap().params.clone();
    p.delta = DVec3::new(0., 0.5, 0.);
    a.run(Command::Preview(p));
    (a, start)
}

#[test]
fn selection_lines_run_with_a_dragged_tool_and_undo_cleanly() {
    for line in LINES {
        let (mut a, start) = dragged(*line == SYMMETRICAL);
        let state = a
            .line_state(line)
            .unwrap_or_else(|| panic!("{line} isn't a command"));
        assert_eq!(state.unavailable, None, "{line} is greyed");
        a.status.clear();
        a.execute(line);
        assert!(!a.status.contains("Drop or Cancel"), "{line}: {}", a.status);
        // Drop what the tool holds now, then take every step back.
        if a.editor.session.live.is_some() {
            a.run(Command::Drop);
        }
        for _ in 0..8 {
            if a.editor.history.undo.is_empty() {
                break;
            }
            a.run(Command::Undo);
        }
        assert!(a.editor.history.undo.is_empty(), "{line}");
        let now = &a.editor.scene;
        assert_eq!(
            now.active().unwrap().mesh.vertices,
            start.active().unwrap().mesh.vertices,
            "{line}: points differ after undoing everything"
        );
        assert_eq!(
            now.active().unwrap().mesh.faces.len(),
            start.active().unwrap().mesh.faces.len(),
            "{line}"
        );
        assert_eq!(now.items.len(), start.items.len(), "{line}");
    }
}

#[test]
fn a_selection_key_works_with_a_dragged_tool() {
    // UIC-307 (the maintainer, 2026-12-05): keys match the menus. `]`
    // (Connected) pressed with Move dragged selects the whole box, keeps
    // the drag as a step and leaves Move on.
    use egui::{Context, Key, vec2};
    let (mut a, _) = dragged(false);
    assert!(crate::input::available("Connected", Mode::Polygon, true));
    let ctx = Context::default();
    let size = vec2(1200., 800.);
    crate::tests::draw(&mut a, &ctx, size, vec![]);
    crate::tests::draw(
        &mut a,
        &ctx,
        size,
        vec![crate::tests::key(Key::CloseBracket)],
    );
    let faces = a.editor.scene.active().unwrap().mesh.faces.len();
    assert_eq!(a.editor.scene.selection.faces.len(), faces, "{}", a.status);
    let live = a.editor.session.live.as_ref().map(|l| l.tool);
    assert_eq!(live, Some(Tool::Move), "{}", a.status);
}
