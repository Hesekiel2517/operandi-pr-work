//! Sketch Extrude against `specifications/sketch-extrude-2026-11-05` (v0):
//! switching the tool on doesn't change the mesh, Precision starts at 30,
//! the last use's value carries over and Reset restores it (SE-D0).
use operandi_core::*;

fn editor() -> Editor {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 1)
        .unwrap()
        .into();
    e.scene.selection.mode = Mode::Polygon;
    e.scene.selection.faces = vec![0].into();
    e.synchronize_identities().unwrap();
    e
}

fn precision(e: &Editor) -> f64 {
    e.session.live.as_ref().unwrap().params.sketch_precision
}

#[test]
fn defaults_carry_over_and_reset() {
    let mut e = editor();
    let source = e.scene.active().unwrap().mesh.clone();
    e.dispatch(Command::Activate(Tool::SketchExtrude)).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh, source);
    assert_eq!(precision(&e), 30.);
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.sketch_precision = 50.;
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Activate(Tool::SketchExtrude)).unwrap();
    assert_eq!(precision(&e), 50., "the last use's value carries over");
    e.dispatch(Command::ResetSketchExtrude).unwrap();
    assert_eq!(precision(&e), 30.);
}

fn stroke(e: &mut Editor, path: &[glam::DVec3]) {
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.sketch_path = path.to_vec();
    e.dispatch(Command::Preview(p)).unwrap();
}

/// #2908: Continue keeps the drawn stroke and the next one grows from its
/// end caps. Each stroke is an undo step.
#[test]
fn a_second_stroke_carries_on_from_the_first() {
    let mut e = editor();
    let source = e.scene.active().unwrap().mesh.clone();
    let normal = source.normal(0);
    let side = normal.any_orthonormal_vector() * 0.3;
    let start = source.center(0);
    e.dispatch(Command::Activate(Tool::SketchExtrude)).unwrap();
    stroke(&mut e, &[start, start + normal + side]);
    let first = e.scene.active().unwrap().mesh.clone();
    e.dispatch(Command::Continue).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh, first);
    let live = e.session.live.as_ref().unwrap();
    assert!(live.params.sketch_path.is_empty());
    let cap = live.base.selection.faces.first().copied().unwrap();
    let end = first.center(cap as usize);
    stroke(&mut e, &[end, end + normal - side]);
    let second = e.scene.active().unwrap().mesh.clone();
    // Four walls more per stroke, and the first stroke's points stay.
    assert_eq!(first.faces.len(), source.faces.len() + 4);
    assert_eq!(second.faces.len(), first.faces.len() + 4);
    for p in &first.vertices {
        assert!(second.vertices.iter().any(|q| q.distance(*p) < 1e-9));
    }
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh, first);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh, source);
    e.dispatch(Command::Redo).unwrap();
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh, second);
}
