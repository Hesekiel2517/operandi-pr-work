//! Polygon Extrude merges the new points that land on the selection's own
//! points (BF-Q1, Jason 2026-12-03): a sideways shift by a polygon's own
//! width reuses the points it lands on and leaves no flat side walls.
use glam::DVec3;
use operandi_core::*;

fn ring(v: Vec<u32>) -> Face {
    Face {
        vertices: v,
        uv: None,
        material: String::new(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

/// An editor holding one selected quad with the given corners.
fn quad(corners: [DVec3; 4]) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh {
        vertices: corners.to_vec(),
        faces: vec![ring(vec![0, 1, 2, 3])].into(),
        ..Default::default()
    }
    .into();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = vec![0];
    e
}

fn unit_quad() -> Editor {
    quad([DVec3::ZERO, DVec3::X, DVec3::new(1., 1., 0.), DVec3::Y])
}

fn preview(e: &mut Editor, mode: ExtrudeMode, extent: DVec3) {
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.extrude_mode = mode;
    p.extent = extent;
    e.dispatch(Command::Preview(p)).unwrap();
}

fn extrude(e: &mut Editor, mode: ExtrudeMode, extent: DVec3) {
    e.dispatch(Command::Activate(Tool::Extrude)).unwrap();
    preview(e, mode, extent);
    e.dispatch(Command::Drop).unwrap();
}

fn mesh(e: &Editor) -> Mesh {
    e.scene.active().unwrap().mesh.to_owned_value()
}

fn counts(e: &Editor) -> (usize, usize) {
    let m = mesh(e);
    (m.vertices.len(), m.faces.len())
}

/// No polygon repeats a point or folds flat.
fn every_polygon_has_area(m: &Mesh) {
    for f in m.faces.iter() {
        let mut points = f.vertices.clone();
        points.sort_unstable();
        points.dedup();
        assert_eq!(points.len(), f.vertices.len(), "{:?}", f.vertices);
        let at = |i: usize| m.vertices[f.vertices[i % f.vertices.len()] as usize];
        let normal = (0..f.vertices.len()).fold(DVec3::ZERO, |n, i| n + at(i).cross(at(i + 1)));
        assert!(normal.length() > 1e-6, "flat polygon {:?}", f.vertices);
    }
}

/// Shifting a flat quad sideways by its width leaves it and its copy side
/// by side, sharing the edge the copy landed on.
#[test]
fn shift_by_its_width_shares_the_landed_edge() {
    let mut e = unit_quad();
    extrude(&mut e, ExtrudeMode::Thick, DVec3::X);
    assert_eq!(counts(&e), (6, 2));
    let m = mesh(&e);
    every_polygon_has_area(&m);
    assert!(m.validate().is_ok());
    // Both caps stay selected, as after any Thick extrude (PE-M-03).
    assert_eq!(e.scene.selection.faces.len(), 2);
}

/// In Shift mode the base moves: only the moved copy is left, plus the
/// side wall that now lies where the base was.
#[test]
fn shift_mode_sideways_keeps_no_flat_walls() {
    let mut e = unit_quad();
    extrude(&mut e, ExtrudeMode::Shift, DVec3::X);
    assert_eq!(counts(&e), (6, 2));
    every_polygon_has_area(&mesh(&e));
}

/// A bent quad shifted along one edge: the copy of the first corner lands
/// on the second corner and is reused; the flat wall along that edge goes.
#[test]
fn bent_quad_reuses_the_one_landed_point() {
    let mut e = quad([DVec3::ZERO, DVec3::X, DVec3::new(1., 1., 0.3), DVec3::Y]);
    extrude(&mut e, ExtrudeMode::Auto, DVec3::X);
    assert_eq!(counts(&e), (7, 5));
    every_polygon_has_area(&mesh(&e));
}

/// A shift that lands nowhere is the ordinary extrude, also after a drag
/// went through a landing spot.
#[test]
fn shift_that_lands_nowhere_is_unchanged() {
    let mut e = unit_quad();
    e.dispatch(Command::Activate(Tool::Extrude)).unwrap();
    preview(&mut e, ExtrudeMode::Thick, DVec3::X);
    assert_eq!(counts(&e), (6, 2));
    preview(&mut e, ExtrudeMode::Thick, DVec3::X * 0.5);
    assert_eq!(counts(&e), (8, 6));
    preview(&mut e, ExtrudeMode::Thick, DVec3::X);
    assert_eq!(counts(&e), (6, 2));
    e.dispatch(Command::Drop).unwrap();
    assert_eq!(counts(&e), (6, 2));
}

/// The shift is a world direction; on a moved and turned item the copy
/// still lands exactly on the quad's own points.
#[test]
fn landed_points_merge_on_a_moved_item() {
    let mut e = unit_quad();
    let item = e.scene.active_mut().unwrap();
    item.transform.translation = DVec3::new(3., 0., 0.);
    item.transform.rotation = DVec3::new(0., std::f64::consts::FRAC_PI_2, 0.);
    // World +Z is the item's -X here.
    extrude(&mut e, ExtrudeMode::Auto, DVec3::Z);
    assert_eq!(counts(&e), (6, 2));
    let m = mesh(&e);
    every_polygon_has_area(&m);
    // The reused points keep their exact coordinates.
    assert!(m.vertices.contains(&DVec3::ZERO));
    assert!(m.vertices.contains(&DVec3::Y));
}

/// One undo step brings the quad back; redo gives the same welded mesh.
#[test]
fn landed_extrude_undoes_and_redoes() {
    let mut e = unit_quad();
    let before = mesh(&e);
    extrude(&mut e, ExtrudeMode::Thick, DVec3::X);
    let after = mesh(&e);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(mesh(&e), before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(mesh(&e), after);
}

/// Cancel leaves the quad as it was.
#[test]
fn landed_extrude_cancels_cleanly() {
    let mut e = unit_quad();
    let before = mesh(&e);
    e.dispatch(Command::Activate(Tool::Extrude)).unwrap();
    preview(&mut e, ExtrudeMode::Thick, DVec3::X);
    e.dispatch(Command::Cancel).unwrap();
    assert_eq!(mesh(&e), before);
}
