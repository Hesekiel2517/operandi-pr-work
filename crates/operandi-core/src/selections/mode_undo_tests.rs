//! Switching the selection mode and Undo (UDM-01..06).
use crate::{Command, Editor, Mode, Tool};

fn boxed() -> Editor {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let id = e.scene.items.last().unwrap().id;
    e.scene.item_mut(id).unwrap().mesh = crate::cube_geometry(glam::DVec3::ZERO, glam::DVec3::ONE)
        .unwrap()
        .into();
    e.scene.select_item(Some(id));
    e
}
fn mode(e: &Editor) -> Mode {
    e.scene.selection.mode
}
fn faces(e: &Editor) -> usize {
    e.scene.active().unwrap().mesh.faces.len()
}

/// The measured example: delete a polygon, switch to Edges, undo twice,
/// redo twice.
#[test]
fn undo_and_redo_walk_through_the_switch() {
    let mut e = boxed();
    e.scene.selection.faces = vec![0].into();
    crate::command_exec::run(&mut e, "delete", &Default::default()).unwrap();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    let mut seen = Vec::new();
    for c in [Command::Undo, Command::Undo, Command::Redo, Command::Redo] {
        e.dispatch(c).unwrap();
        seen.push((mode(&e), faces(&e)));
    }
    assert_eq!(
        seen,
        [
            (Mode::Polygon, 5),
            (Mode::Polygon, 6),
            (Mode::Polygon, 5),
            (Mode::Edge, 5)
        ]
    );
}

#[test]
fn each_switch_is_a_step_and_the_same_mode_is_none() {
    let mut e = boxed();
    for m in [Mode::Edge, Mode::Edge, Mode::Vertex] {
        e.dispatch(Command::Mode(m)).unwrap();
    }
    assert_eq!(e.history.undo.len(), 2);
    assert_eq!(e.history.undo[0].label, "Selection Mode: Edges");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(mode(&e), Mode::Edge);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(mode(&e), Mode::Polygon);
}

#[test]
fn a_switch_after_undo_clears_redo_but_the_same_mode_keeps_it() {
    let mut e = boxed();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    assert_eq!(e.history.redo.len(), 1);
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    assert!(e.history.redo.is_empty());
}

/// Materials mode is a mode too, and comes back with Undo and Redo.
#[test]
fn a_tag_mode_is_one_step() {
    let mut e = boxed();
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    e.dispatch(Command::EnterTagMode { convert: false })
        .unwrap();
    assert_eq!(e.history.undo.len(), 2);
    assert!(e.scene.tag_mode().is_some());
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.tag_mode().is_none());
    assert_eq!(mode(&e), Mode::Vertex);
    e.dispatch(Command::Redo).unwrap();
    assert!(e.scene.tag_mode().is_some());
}

/// Switching drops an open tool, then switches. A tool that changed
/// nothing leaves only the switch to undo.
#[test]
fn an_idle_tool_adds_no_step() {
    let mut e = boxed();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    assert!(e.session.live.is_none());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!((mode(&e), faces(&e)), (Mode::Polygon, 6));
}

/// Move, drop, switch, undo it all, redo it all: Redo reaches the switch
/// and ends in Edges with the polygon moved.
#[test]
fn redo_after_a_dropped_tool_reaches_the_switch() {
    let mut e = boxed();
    e.scene.selection.faces = vec![0].into();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let still = e.scene.clone();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = glam::DVec3::Y * 2.0;
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    let end = e.scene.clone();
    assert!(end.active().unwrap().mesh != still.active().unwrap().mesh);
    while !e.history.undo.is_empty() {
        e.dispatch(Command::Undo).unwrap();
    }
    assert_eq!(mode(&e), Mode::Polygon);
    while !e.history.redo.is_empty() {
        e.dispatch(Command::Redo).unwrap();
    }
    assert_eq!(mode(&e), Mode::Edge);
    assert!(e.scene == end);
}
