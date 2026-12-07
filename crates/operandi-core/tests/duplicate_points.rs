//! Ctrl+Shift copies loose points in Vertex mode (#799): the command a
//! Ctrl+Shift transform drag runs before it drags
//! (`Command::DuplicateSelectedPolygons`, HM-06) also copies selected
//! points no polygon uses, such as an Instancer's point cloud. Acceptance
//! criteria:
//!
//! 1. Selected loose points are copied into the same mesh, the copies are
//!    selected, the originals stay where they were.
//! 2. The copies keep their vertex maps (Replica Rotation and the like).
//! 3. On a cloud with stable instance ids (Replica Id) each copy gets an id
//!    of its own; the originals keep theirs.
//! 4. Whole polygons and loose points selected together are both copied.
//! 5. Nothing copyable (a lone point of a polygon) is refused and leaves
//!    the scene as it was.
//! 6. One undo step; Undo takes the copies away, Redo brings them back,
//!    and the result survives save and reopen.
use glam::DVec3;
use operandi_core::replicator::{ID_MAP, ROTATION_MAP, point_ids};
use operandi_core::*;

fn point_map(kind: &str, dimension: u8, points: Vec<(u32, Vec<f64>)>) -> TypedMap {
    TypedMap {
        kind: kind.into(),
        dimension,
        zero_default: false,
        points: points.into_iter().collect(),
        corners: Vec::new(),
    }
}

/// A points-only cloud of four points on X with stable ids 10..13 and a
/// rotation on point 1; Vertex mode with points 1 and 2 selected.
fn cloud() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let mut mesh = Mesh {
        vertices: (0..4).map(|i| DVec3::new(i as f64, 0., 0.)).collect(),
        ..Default::default()
    };
    let maps = &mut mesh.attributes.typed_maps;
    maps.insert(
        ID_MAP.into(),
        point_map(
            "weight1",
            1,
            (0..4).map(|v| (v, vec![10. + v as f64])).collect(),
        ),
    );
    maps.insert(
        ROTATION_MAP.into(),
        point_map("vector3", 3, vec![(1, vec![0., 0.5, 0.])]),
    );
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    e.scene.selection.vertices = vec![1, 2].into();
    e.history.undo.clear();
    e
}

fn mesh(e: &Editor) -> Mesh {
    (*e.scene.active().unwrap().mesh).clone()
}

#[test]
fn loose_points_are_copied_and_the_copies_selected() {
    let mut e = cloud();
    let before = mesh(&e);
    assert!(e.only_loose_points_selected());
    e.dispatch(Command::DuplicateSelectedPolygons).unwrap();
    let after = mesh(&e);
    assert_eq!(after.vertices.len(), 6);
    assert_eq!(after.vertices[..4], before.vertices[..], "originals stay");
    assert_eq!(after.vertices[4], before.vertices[1]);
    assert_eq!(after.vertices[5], before.vertices[2]);
    assert!(after.faces.is_empty());
    assert_eq!(e.scene.selection.vertices, vec![4, 5]);
    assert_eq!(e.history.undo.len(), 1);
    assert_eq!(e.history.undo.last().unwrap().label, "Duplicate Points");
}

#[test]
fn copies_keep_their_vertex_maps() {
    let mut e = cloud();
    e.dispatch(Command::DuplicateSelectedPolygons).unwrap();
    let after = mesh(&e);
    let rotation = &after.attributes.typed_maps[ROTATION_MAP];
    assert_eq!(rotation.points.get(&4), Some(&vec![0., 0.5, 0.]));
    assert_eq!(rotation.points.get(&1), Some(&vec![0., 0.5, 0.]));
    assert_eq!(rotation.points.get(&5), None);
}

#[test]
fn copies_get_ids_of_their_own() {
    let mut e = cloud();
    e.dispatch(Command::DuplicateSelectedPolygons).unwrap();
    let after = mesh(&e);
    let ids = point_ids(&after);
    assert_eq!(ids[..4], [10, 11, 12, 13], "originals keep their ids");
    assert_eq!(ids[4..], [14, 15]);
    // Written into the map, so they stay when points change later.
    let map = &after.attributes.typed_maps[ID_MAP];
    assert_eq!(map.points.get(&4), Some(&vec![14.]));
    assert_eq!(map.points.get(&5), Some(&vec![15.]));
}

#[test]
fn whole_polygons_and_loose_points_are_copied_together() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let mut m = Mesh {
        vertices: vec![
            DVec3::ZERO,
            DVec3::X,
            DVec3::new(1., 1., 0.),
            DVec3::Y,
            DVec3::new(5., 0., 0.),
        ],
        ..Default::default()
    };
    m.faces.push(Face {
        vertices: vec![0, 1, 2, 3],
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    });
    e.scene.active_mut().unwrap().mesh = m.into();
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    e.scene.selection.vertices = vec![0, 1, 2, 3, 4].into();
    assert!(!e.only_loose_points_selected());
    e.dispatch(Command::DuplicateSelectedPolygons).unwrap();
    let after = mesh(&e);
    assert_eq!(after.faces.len(), 2);
    assert_eq!(after.vertices.len(), 10);
    assert_eq!(after.vertices[9], DVec3::new(5., 0., 0.));
    assert_eq!(e.scene.selection.vertices, vec![5, 6, 7, 8, 9]);
    assert_eq!(e.history.undo.last().unwrap().label, "Duplicate Polygons");
}

#[test]
fn a_lone_polygon_point_is_refused_and_changes_nothing() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    e.scene.selection.vertices = vec![0].into();
    e.history.undo.clear();
    let before = e.scene.clone();
    assert!(!e.only_loose_points_selected());
    let error = e.dispatch(Command::DuplicateSelectedPolygons).unwrap_err();
    assert!(error.to_string().contains("Nothing whole"), "{error}");
    assert!(e.scene == before);
    assert!(e.history.undo.is_empty());
}

#[test]
fn undo_redo_and_reopen_agree() {
    let mut e = cloud();
    let before = mesh(&e);
    e.dispatch(Command::DuplicateSelectedPolygons).unwrap();
    let after = mesh(&e);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(mesh(&e), before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(mesh(&e), after);
    let reopened = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(
        point_ids(&reopened.active().unwrap().mesh),
        point_ids(&after)
    );
    assert_eq!(reopened.active().unwrap().mesh.vertices, after.vertices);
}
