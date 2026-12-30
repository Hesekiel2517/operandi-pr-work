//! Sketch Extrude strokes drawn with the mouse: a second stroke carries on
//! from the end of the first (#2908).
use crate::tools::drag_anywhere_tests::Rig;
use crate::*;

fn rig() -> Rig {
    let mut rig = Rig::new(Mode::Polygon);
    // From the side, so a stroke leaves the grid's plane.
    rig.a.camera.view = View::Perspective;
    rig.a.camera.yaw = 0.9;
    rig.a.camera.pitch = 0.4;
    rig.activate(Tool::SketchExtrude);
    rig
}

fn mesh(rig: &Rig) -> operandi_core::Mesh {
    (*rig.a.editor.scene.active().unwrap().mesh).clone()
}

/// The middle of the selected end cap, in the world.
fn cap(rig: &Rig) -> DVec3 {
    let faces = &rig.a.editor.scene.selection.faces;
    assert_eq!(faces.len(), 1);
    mesh(rig).center(faces[0] as usize)
}

fn on_screen(rig: &Rig, p: DVec3) -> Pos2 {
    rig.a.camera.project(p, rig.a.viewport_rect).unwrap().0
}

fn keeps_every_point(before: &operandi_core::Mesh, after: &operandi_core::Mesh) -> bool {
    let kept = |p: &DVec3| after.vertices.iter().any(|q| q.distance(*p) < 1e-9);
    before.vertices.iter().all(kept)
}

#[test]
fn a_second_stroke_carries_on_from_the_first() {
    let mut rig = rig();
    let source = mesh(&rig);
    let from = on_screen(&rig, cap(&rig));
    rig.drag(from, vec2(70., -50.));
    let first = mesh(&rig);
    assert!(first.faces.len() > source.faces.len(), "{}", rig.a.status);
    let end = cap(&rig);

    let from = on_screen(&rig, end);
    rig.drag(from, vec2(20., -90.));
    let second = mesh(&rig);
    assert!(second.faces.len() > first.faces.len(), "{}", rig.a.status);
    assert!(keeps_every_point(&first, &second), "the first stroke stays");
    // The stroke's points start where the new geometry does.
    let drawn = rig.a.sketch_feedback_points();
    assert!(drawn[0].distance(end) < 1e-6, "{drawn:?} {end}");
    let last = *drawn.last().unwrap();
    assert!(cap(&rig).distance(last) < 1e-6, "ends at the stroke's end");

    rig.a.run(Command::Drop);
    rig.a.run(Command::Undo);
    assert_eq!(mesh(&rig), first, "one undo step per stroke");
    rig.a.run(Command::Undo);
    assert_eq!(mesh(&rig), source);
}

/// A click that draws nothing keeps the stroke, and Esc takes back only
/// what was drawn after it.
#[test]
fn a_click_keeps_the_stroke() {
    let mut rig = rig();
    let from = on_screen(&rig, cap(&rig));
    rig.drag(from, vec2(70., -50.));
    let first = mesh(&rig);
    let from = on_screen(&rig, cap(&rig));
    rig.drag(from, vec2(0., 0.));
    assert_eq!(mesh(&rig), first, "{}", rig.a.status);
    rig.drag(from, vec2(20., -90.));
    assert_ne!(mesh(&rig), first);
    rig.a.run(Command::Cancel);
    assert_eq!(mesh(&rig), first);
}

/// A stroke that ends on a point the tool refuses keeps its last good shape
/// when the next one starts.
#[test]
fn a_stroke_after_a_refused_point_carries_on() {
    let mut rig = rig();
    let from = on_screen(&rig, cap(&rig));
    rig.drag(from, vec2(70., -50.));
    let first = mesh(&rig);
    let live = rig.a.editor.session.live.as_mut().unwrap();
    live.preview_error = Some("retraced".into());
    let from = on_screen(&rig, cap(&rig));
    rig.drag(from, vec2(20., -90.));
    let second = mesh(&rig);
    assert!(second.faces.len() > first.faces.len(), "{}", rig.a.status);
    assert!(keeps_every_point(&first, &second));
}
