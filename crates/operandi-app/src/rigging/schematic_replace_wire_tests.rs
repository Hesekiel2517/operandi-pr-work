//! An input takes one wire (Sylvain, 2026-12-17): a wire let go on a
//! taken input asks before it replaces the old one.
use operandi_core::schematic_pages::{self, PageId};

use super::schematic_canvas_tests::Rig;
use super::schematic_replace_wire::check;
use super::schematic_ui::connect_line;

/// Puts the scene's middle item (the Math node's item) on the page too.
fn with_middle_item() -> Rig {
    let mut rig = Rig::new();
    let ws = rig.s.a.editor.scene.animation.rig.workspaces[0].id;
    let b = rig.item(1);
    rig.s.a.execute(&format!(
        "operandi.rig.schematicPlace workspace:{ws} place:{b}@0/300"
    ));
    assert!(
        rig.s.a.history.log.records.back().is_some_and(|r| r.ok),
        "{}",
        rig.s.a.status
    );
    rig
}

/// The wires into `to_port` of `to` on the scene's page.
fn into(rig: &Rig, to: &str, to_port: &str) -> Vec<(String, String)> {
    let scene = &rig.s.a.editor.scene;
    let ws = scene.animation.rig.workspaces[0].id;
    let view = schematic_pages::page(scene, PageId::Saved(ws), &Default::default());
    view.schematic
        .wires
        .iter()
        .filter(|w| w.to == to && w.to_port == to_port)
        .map(|w| (w.from.clone(), w.from_port.clone()))
        .collect()
}

/// Lets a wire go from `from` to `to` and, when asked, answers OK.
fn replace(rig: &mut Rig, from: (&str, &str), to: (&str, &str)) {
    let scene = &rig.s.a.editor.scene;
    let ws = scene.animation.rig.workspaces[0].id;
    let view = schematic_pages::page(scene, PageId::Saved(ws), &Default::default());
    let model = &view.schematic;
    let line = connect_line(model, from.0, from.1, to.0, to.1).unwrap();
    let ask = match check(model, from, to, line) {
        Some(Err(ask)) => ask,
        other => panic!("expected a question, got {other:?}"),
    };
    assert!(
        ask.message.contains("already has a wire"),
        "{}",
        ask.message
    );
    rig.s.a.schematic_run(ask.lines);
}

#[test]
fn a_free_input_wires_straight_away() {
    let rig = with_middle_item();
    let (a, b) = (rig.item(0), rig.item(1));
    let scene = &rig.s.a.editor.scene;
    let ws = scene.animation.rig.workspaces[0].id;
    let view = schematic_pages::page(scene, PageId::Saved(ws), &Default::default());
    let line = connect_line(&view.schematic, &a, "rot.Z", &b, "pos.Y").unwrap();
    assert_eq!(
        check(&view.schematic, (&a, "rot.Z"), (&b, "pos.Y"), line.clone()),
        Some(Ok(line))
    );
}

#[test]
fn the_same_wire_again_does_nothing() {
    let rig = Rig::new();
    let (a, piece) = (rig.item(0), rig.piece_key());
    let scene = &rig.s.a.editor.scene;
    let ws = scene.animation.rig.workspaces[0].id;
    let view = schematic_pages::page(scene, PageId::Saved(ws), &Default::default());
    let line = connect_line(&view.schematic, &a, "pos.X", &piece, "A").unwrap();
    assert_eq!(
        check(&view.schematic, (&a, "pos.X"), (&piece, "A"), line),
        None
    );
}

#[test]
fn replacing_a_modifier_input_leaves_one_wire_in_one_undo_step() {
    let mut rig = with_middle_item();
    let (a, b, piece) = (rig.item(0), rig.item(1), rig.piece_key());
    assert_eq!(into(&rig, &piece, "A"), [(a.clone(), "pos.X".into())]);
    let steps = rig.s.a.editor.history.undo.len();
    replace(&mut rig, (&b, "pos.Y"), (&piece, "A"));
    assert_eq!(into(&rig, &piece, "A"), [(b, "pos.Y".into())]);
    assert_eq!(rig.s.a.editor.history.undo.len(), steps + 1);
    rig.s.a.execute("app.undo");
    assert_eq!(into(&rig, &piece, "A"), [(a, "pos.X".into())]);
}

#[test]
fn replacing_a_linked_channel_removes_the_old_link() {
    let mut rig = with_middle_item();
    let (a, b, c) = (rig.item(0), rig.item(1), rig.item(2));
    assert_eq!(into(&rig, &c, "scl.Z"), [(b, "pos.X".into())]);
    replace(&mut rig, (&a, "pos.X"), (&c, "scl.Z"));
    assert_eq!(into(&rig, &c, "scl.Z"), [(a, "pos.X".into())]);
}

#[test]
fn a_drop_on_a_taken_input_waits_for_the_answer() {
    let mut rig = with_middle_item();
    let (a, b, piece) = (rig.item(0), rig.item(1), rig.piece_key());
    let scene = &rig.s.a.editor.scene;
    let ws = scene.animation.rig.workspaces[0].id;
    let view = schematic_pages::page(scene, PageId::Saved(ws), &Default::default());
    let mut lines = vec![];
    rig.s
        .a
        .schematic_drop(&view.schematic, &b, "pos.Y", &piece, "A", None, &mut lines);
    assert!(
        lines.is_empty(),
        "nothing runs before the answer: {lines:?}"
    );
    assert!(rig.s.a.schematic.replace.is_some());
    assert_eq!(into(&rig, &piece, "A"), [(a, "pos.X".into())]);
}
