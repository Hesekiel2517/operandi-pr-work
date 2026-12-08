//! Pen Merge (drag-tool parity v0.2, DT-15): with Merge on, a point drawn
//! on an existing point of the mesh reuses it. Original test shapes.
use glam::DVec3;
use operandi_core::*;

/// An empty mesh with one Pen triangle in it (3 points).
fn editor_with_triangle() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    draw(&mut e, &[DVec3::ZERO, DVec3::X, DVec3::Y], false);
    assert_eq!(e.scene.active().unwrap().mesh.vertices.len(), 3);
    e
}

fn draw(e: &mut Editor, points: &[DVec3], merge: bool) {
    e.dispatch(Command::PenStart).unwrap();
    e.dispatch(Command::PenOptions(PenOptions {
        merge,
        plane_normal: DVec3::Z,
        ..Default::default()
    }))
    .unwrap();
    for &p in points {
        e.dispatch(Command::PenCapture(p)).unwrap();
    }
    e.dispatch(Command::Drop).unwrap();
}

/// A quad whose first corner is the triangle's point at X.
const QUAD: [DVec3; 4] = [
    DVec3::X,
    DVec3::new(2., 0., 0.),
    DVec3::new(2., 1., 0.),
    DVec3::new(1.5, 1., 0.),
];

#[test]
fn merge_on_reuses_the_point_drawn_on() {
    let mut e = editor_with_triangle();
    let before = e.scene.clone();
    draw(&mut e, &QUAD, true);
    let mesh = &e.scene.active().unwrap().mesh;
    assert_eq!(mesh.vertices.len(), 6, "3 + 4 - 1 shared");
    assert_eq!(mesh.faces.len(), 2);
    assert!(
        mesh.faces[1].vertices.contains(&1),
        "the quad uses the old point"
    );
    assert_eq!(
        e.scene.selection.faces,
        vec![1],
        "the new polygon is selected"
    );
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene == before);
}

#[test]
fn merge_off_by_default_makes_a_new_point() {
    assert!(!PenOptions::default().merge);
    let mut e = editor_with_triangle();
    draw(&mut e, &QUAD, false);
    assert_eq!(e.scene.active().unwrap().mesh.vertices.len(), 7);
}

#[test]
fn merge_on_away_from_every_point_changes_nothing_else() {
    let mut e = editor_with_triangle();
    let far = QUAD.map(|p| p + DVec3::new(5., 0., 0.));
    draw(&mut e, &far, true);
    assert_eq!(e.scene.active().unwrap().mesh.vertices.len(), 7);
}
