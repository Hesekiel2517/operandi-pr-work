//! With Move, Rotate, Scale or Transform live, every selection operation
//! (More, Less, Loop, Ring, Select All, Invert, Convert ...) keeps the tool
//! and re-targets it like Grow and Shrink (UIC-306; Jason 2026-11-21): the
//! handle follows the new selection. Original test data.
use glam::DVec3;
use operandi_core::*;

/// One unit box in Polygon mode with face 0 selected.
fn fixture() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.items.last_mut().unwrap();
    item.mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    let id = item.id;
    e.dispatch(Command::SelectItem(Some(id))).unwrap();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = vec![0].into();
    e.history.undo.clear();
    e
}
fn tool(e: &Editor) -> Option<Tool> {
    e.session.live.as_ref().map(|l| l.tool)
}
fn center(e: &Editor) -> DVec3 {
    e.session
        .live
        .as_ref()
        .unwrap()
        .action_frame
        .unwrap()
        .center
}
fn preview(e: &mut Editor, delta: DVec3) {
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = delta;
    e.dispatch(Command::Preview(p)).unwrap();
}

#[test]
fn invert_keeps_move_and_moves_its_handle() {
    let mut e = fixture();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let one = center(&e);
    e.dispatch(Command::Selection(SelectionOperation::Invert))
        .unwrap();
    assert_eq!(tool(&e), Some(Tool::Move));
    assert_eq!(e.scene.selection.faces.len(), 5);
    assert!((center(&e) - one).length() > 1e-6, "handle follows");
    e.dispatch(Command::Selection(SelectionOperation::Invert))
        .unwrap();
    assert_eq!(tool(&e), Some(Tool::Move));
    assert_eq!(e.scene.selection.faces, vec![0]);
    assert!((center(&e) - one).length() < 1e-9);
}

#[test]
fn rotate_scale_and_transform_stay_live_through_selection_ops() {
    for t in [Tool::Rotate, Tool::Scale, Tool::Transform] {
        let mut e = fixture();
        e.dispatch(Command::Activate(t)).unwrap();
        for op in [
            SelectionOperation::More,
            SelectionOperation::Less,
            SelectionOperation::Loop,
            SelectionOperation::Ring,
            SelectionOperation::Invert,
            SelectionOperation::All,
        ] {
            let _ = e.dispatch(Command::Selection(op));
            assert_eq!(tool(&e), Some(t), "{t:?} {op:?}");
        }
    }
}

#[test]
fn a_refused_selection_op_leaves_the_tool_and_scene_alone() {
    let mut e = fixture();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    preview(&mut e, DVec3::Y);
    let scene = e.scene.clone();
    // Polygon mode has no loop to step to from a lone face.
    if e.dispatch(Command::Selection(SelectionOperation::NextLoop))
        .is_err()
    {
        assert_eq!(tool(&e), Some(Tool::Move));
        assert!(e.scene == scene);
        assert_eq!(e.session.live.as_ref().unwrap().params.delta, DVec3::Y);
    }
}

#[test]
fn other_tools_still_wait_for_a_drop() {
    let mut e = fixture();
    e.dispatch(Command::Activate(Tool::Bevel)).unwrap();
    assert!(
        e.dispatch(Command::Selection(SelectionOperation::More))
            .is_err()
    );
    assert_eq!(tool(&e), Some(Tool::Bevel));
    assert_eq!(e.scene.selection.faces, vec![0]);
}
