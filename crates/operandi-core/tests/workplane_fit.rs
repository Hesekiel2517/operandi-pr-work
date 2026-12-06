//! Align the work plane to the selection (issue #142): fixed through the
//! middle of the selection, in the major plane that faces it; `None` with
//! nothing selected.
use glam::DVec3;
use operandi_core::workplane_fit::{fit_workplane, nearest_major_plane};
use operandi_core::*;

/// A 2 m cube around the origin as the active mesh, in `mode`.
fn cube_editor(mode: Mode) -> Editor {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh =
        cube_geometry(DVec3::ZERO, DVec3::splat(2.)).unwrap().into();
    e.synchronize_identities().unwrap();
    e.scene.selection.mode = mode;
    e
}

/// The cube's polygon facing `normal`.
fn face_facing(e: &Editor, normal: DVec3) -> u32 {
    let mesh = &e.scene.active().unwrap().mesh;
    (0..mesh.faces.len())
        .find(|&f| mesh.normal(f).dot(normal) > 0.99)
        .unwrap() as u32
}

fn close(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < 1e-9
}

#[test]
fn a_polygon_gives_the_plane_facing_it_through_its_middle() {
    for (normal, plane) in [(DVec3::Y, 0), (DVec3::X, 1), (DVec3::Z, 2), (-DVec3::Y, 0)] {
        let mut e = cube_editor(Mode::Polygon);
        e.scene.selection.faces = vec![face_facing(&e, normal)].into();
        let w = fit_workplane(&e.scene).unwrap();
        assert!(w.fixed);
        assert_eq!(w.plane, plane, "face facing {normal}");
        assert!(close(w.center, normal), "centre {} for {normal}", w.center);
    }
}

#[test]
fn nothing_selected_fits_nothing() {
    let e = cube_editor(Mode::Polygon);
    assert_eq!(fit_workplane(&e.scene), None);
    let e = cube_editor(Mode::Vertex);
    assert_eq!(fit_workplane(&e.scene), None);
    let mut e = cube_editor(Mode::Item);
    e.scene.selection.item = None;
    assert_eq!(fit_workplane(&e.scene), None);
}

#[test]
fn edges_and_points_use_the_polygons_around_them() {
    // The top face's four edges: the polygons around them sum to +Y.
    let mut e = cube_editor(Mode::Edge);
    let mesh = &e.scene.active().unwrap().mesh;
    let top = &mesh.faces[face_facing(&e, DVec3::Y) as usize].vertices;
    let edges: Vec<(u32, u32)> = (0..top.len())
        .map(|i| (top[i], top[(i + 1) % top.len()]))
        .collect();
    e.scene.selection.edges = edges.into();
    let w = fit_workplane(&e.scene).unwrap();
    assert_eq!(w.plane, 0);
    assert!(close(w.center, DVec3::Y));

    // The +X face's points in Vertex mode.
    let mut e = cube_editor(Mode::Vertex);
    let side = e.scene.active().unwrap().mesh.faces[face_facing(&e, DVec3::X) as usize]
        .vertices
        .clone();
    e.scene.selection.vertices = side.into();
    let w = fit_workplane(&e.scene).unwrap();
    assert_eq!(w.plane, 1);
    assert!(close(w.center, DVec3::X));
}

#[test]
fn a_moved_and_turned_mesh_is_fitted_in_world_space() {
    let mut e = cube_editor(Mode::Polygon);
    e.scene.selection.faces = vec![face_facing(&e, DVec3::Y)].into();
    let item = e.scene.active_mut().unwrap();
    item.transform.translation = DVec3::new(5., 0., 0.);
    // A quarter turn about Z takes the top face (+Y) to -X.
    item.transform.rotation = DVec3::new(0., 0., 90f64.to_radians());
    let w = fit_workplane(&e.scene).unwrap();
    assert_eq!(w.plane, 1);
    assert!(close(w.center, DVec3::new(4., 0., 0.)), "{}", w.center);
}

#[test]
fn items_fit_through_their_positions_and_the_primary_items_up() {
    let mut e = cube_editor(Mode::Item);
    let id = e.scene.selection.item.unwrap();
    e.scene.item_mut(id).unwrap().transform.translation = DVec3::new(0., 3., 0.);
    let w = fit_workplane(&e.scene).unwrap();
    assert_eq!(w.plane, 0);
    assert!(close(w.center, DVec3::new(0., 3., 0.)));
    // Turned onto its side: its up is world X.
    e.scene.item_mut(id).unwrap().transform.rotation = DVec3::new(0., 0., 90f64.to_radians());
    assert_eq!(fit_workplane(&e.scene).unwrap().plane, 1);
}

#[test]
fn a_slanted_normal_takes_the_nearest_major_plane() {
    assert_eq!(nearest_major_plane(DVec3::new(0.2, 0.3, 0.9)), 2);
    assert_eq!(nearest_major_plane(DVec3::new(-0.8, 0.5, 0.1)), 1);
    assert_eq!(nearest_major_plane(DVec3::new(0.1, -0.7, 0.6)), 0);
    assert_eq!(nearest_major_plane(DVec3::ZERO), 0);
    assert_eq!(nearest_major_plane(DVec3::NAN), 0);
}

#[test]
fn the_fitted_plane_is_accepted_by_the_workplane_command() {
    let mut e = cube_editor(Mode::Polygon);
    e.scene.selection.faces = vec![face_facing(&e, DVec3::Z)].into();
    let w = fit_workplane(&e.scene).unwrap();
    e.dispatch(Command::Workplane(w.clone())).unwrap();
    assert_eq!(e.scene.workplane, w);
}
