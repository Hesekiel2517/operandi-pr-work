//! UIC-307: the UV tab's buttons run with a tool on. Every `operandi.uv.*`
//! line the UV toolbox forms hold is tried with Move dragged on a box's
//! top polygon: the form must not grey it, it must not ask for the tool
//! to be dropped, and undoing everything afterwards must give back the
//! mesh exactly (nothing recorded the tool's preview).
use crate::*;
use glam::DVec3;

const FORMS: [&str; 2] = [
    include_str!("../../assets/forms/toolbox.uv.json"),
    include_str!("../../assets/forms/toolbox.uv.ops.json"),
];

/// Every distinct `operandi.uv.*` command line in the UV toolbox forms.
fn lines() -> Vec<String> {
    let mut found = Vec::new();
    for form in FORMS {
        for piece in form.split("\"operandi.uv.").skip(1) {
            let rest = piece.split('"').next().unwrap_or_default();
            let line = format!("operandi.uv.{rest}");
            if !found.contains(&line) {
                found.push(line);
            }
        }
    }
    found
}

/// The box in Polygon mode, its top selected, Move on and dragged.
fn dragged() -> (Operandi, operandi_core::Scene) {
    let mut a = crate::tests::box_app();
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
fn uv_lines_run_with_a_dragged_tool_and_undo_cleanly() {
    let lines = lines();
    assert!(lines.len() > 20, "the forms lost their UV lines");
    for line in &lines {
        let (mut a, start) = dragged();
        if let Some(state) = a.line_state(line) {
            assert_ne!(
                state.unavailable.as_deref(),
                Some(crate::unavailable::TOOL_ACTIVE),
                "{line} is greyed"
            );
        }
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
        let now = &a.editor.scene.active().unwrap().mesh;
        let start = &start.active().unwrap().mesh;
        assert_eq!(now.vertices, start.vertices, "{line}: points differ");
        assert_eq!(now.uv_maps, start.uv_maps, "{line}: UVs differ");
    }
}
