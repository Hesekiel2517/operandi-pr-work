//! MK-A01 core acceptance for MP-C01 Make (MK-C01..03).
//!
//! Inputs come from the admitted original fixture MK-F01; every expected Scene
//! is written out literally (fixture loops and tags, hand-listed attribute
//! rows). Nothing expected is produced by running Make.
use glam::DVec3;
use operandi_core::*;

fn make_editor(points: &[(f64, f64)], loops: &[&[u32]], edges: Vec<(u32, u32)>) -> Editor {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh {
        vertices: points.iter().map(|&(x, y)| DVec3::new(x, y, 0.)).collect(),
        faces: loops
            .iter()
            .map(|l| Face {
                vertices: l.to_vec(),
                uv: None,
                material: "Grid".into(),
                material_label: Some("Grid".into()),
                part: None,
                smooth: true,
            })
            .collect(),
        ..Default::default()
    }
    .into();
    e.scene.selection.mode = Mode::Edge;
    e.scene.selection.edges = edges.into();
    e.scene.validate().unwrap();
    e
}

#[test]
fn make_completes_a_missing_corner_with_a_new_point() {
    // An L of three quads; the inner corner's two edges get a fourth point.
    let points = [
        (0., 0.),
        (1., 0.),
        (2., 0.),
        (0., 1.),
        (1., 1.),
        (2., 1.),
        (0., 2.),
        (1., 2.),
    ];
    let mut e = make_editor(
        &points,
        &[&[0, 1, 4, 3], &[1, 2, 5, 4], &[3, 4, 7, 6]],
        vec![(4, 5), (4, 7)],
    );
    e.dispatch(Command::MakePolygon).unwrap();
    let m = &e.scene.active().unwrap().mesh;
    m.validate().unwrap();
    assert_eq!(m.vertices.len(), 9);
    assert_eq!(m.vertices[8], DVec3::new(2., 2., 0.));
    let made = m.faces.last().unwrap();
    assert_eq!(made.vertices.len(), 4);
    assert_eq!(
        made.material_label.as_deref(),
        Some("Grid"),
        "tags from the first edge's polygon"
    );
    // Consistent with its neighbours: no exceptional edge uses.
    assert!(m.attributes.extrude_edge_uses.is_empty());
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh.vertices.len(), 8);
}

/// A 2 x 2 grid of quads (point `y * 3 + x`), wound counter-clockwise.
fn grid_with(edges: Vec<(u32, u32)>) -> Editor {
    let points: Vec<(f64, f64)> = (0..9).map(|i| ((i % 3) as f64, (i / 3) as f64)).collect();
    make_editor(
        &points,
        &[&[0, 1, 4, 3], &[1, 2, 5, 4], &[3, 4, 7, 6], &[4, 5, 8, 7]],
        edges,
    )
}

fn sorted(points: &[u32]) -> Vec<u32> {
    let mut points = points.to_vec();
    points.sort();
    points
}

/// The polygon Make adds for `edges` on the grid, as its points in order
/// starting from the lowest, after checking the mesh and its winding.
fn made_from(edges: Vec<(u32, u32)>) -> Vec<u32> {
    let mut e = grid_with(edges);
    e.dispatch(Command::MakePolygon).unwrap();
    let m = &e.scene.active().unwrap().mesh;
    m.validate().unwrap();
    assert_eq!(m.faces.len(), 5);
    assert_eq!(m.vertices.len(), 9, "no new point");
    assert!(
        m.attributes.extrude_edge_uses.is_empty(),
        "wound like its neighbours"
    );
    let mut made = m.faces[4].vertices.clone();
    let lowest = made
        .iter()
        .position(|&v| v == *made.iter().min().unwrap())
        .unwrap();
    made.rotate_left(lowest);
    made
}

#[test]
fn an_open_chain_of_edges_makes_one_polygon_through_its_points() {
    // Up the right border and along the top: [2,5] + [5,8] + [8,7].
    // Wound against the grid's own uses of those edges (5→2, 8→5, 7→8).
    assert_eq!(made_from(vec![(2, 5), (5, 8), (7, 8)]), vec![2, 7, 8, 5]);
    // One edge more along the bottom makes a five-sided polygon.
    assert_eq!(
        made_from(vec![(1, 2), (2, 5), (5, 8), (7, 8)]),
        vec![1, 7, 8, 5, 2]
    );
}

#[test]
fn the_chain_is_followed_whatever_order_its_edges_were_picked_in() {
    assert_eq!(
        made_from(vec![(7, 8), (1, 2), (5, 8), (2, 5)]),
        vec![1, 7, 8, 5, 2]
    );
}

#[test]
fn one_edge_is_refused() {
    let mut e = grid_with(vec![(7, 8)]);
    let error = e.dispatch(Command::MakePolygon).unwrap_err().to_string();
    assert!(error.contains("two or more connected edges"), "{error}");
    assert_eq!(e.scene.active().unwrap().mesh.faces.len(), 4);
}

#[test]
fn a_branching_selection_is_not_a_chain() {
    // Three edges meeting at point 5: no chain, so nothing is made.
    let mut e = grid_with(vec![(2, 5), (5, 8), (4, 5)]);
    let error = e.dispatch(Command::MakePolygon).unwrap_err().to_string();
    assert!(error.contains("join end to end"), "{error}");
    assert_eq!(e.scene.active().unwrap().mesh.faces.len(), 4);
}

#[test]
fn make_refuses_two_separate_edges() {
    // Two quads with a gap between x = 1 and x = 2.
    let points = [
        (0., 0.),
        (1., 0.),
        (1., 1.),
        (0., 1.),
        (2., 0.),
        (3., 0.),
        (3., 1.),
        (2., 1.),
    ];
    let mut e = make_editor(
        &points,
        &[&[0, 1, 2, 3], &[4, 5, 6, 7]],
        vec![(1, 2), (4, 7)],
    );
    // make-edges-2026-11-06 A2: border edges of two separate quads make
    // nothing (was a bridging quad before that spec).
    assert!(e.dispatch(Command::MakePolygon).is_err());
    assert_eq!(e.scene.active().unwrap().mesh.faces.len(), 2);
}

#[test]
fn each_group_of_connected_edges_makes_its_own_polygon() {
    // Two corners of the grid, picked interleaved: [2,5] + [5,8] + [8,7]
    // up the right and along the top, [1,0] + [0,3] + [3,6] along the
    // bottom and up the left.
    let mut e = grid_with(vec![(5, 8), (0, 1), (2, 5), (0, 3), (7, 8), (3, 6)]);
    e.dispatch(Command::MakePolygon).unwrap();
    let m = &e.scene.active().unwrap().mesh;
    m.validate().unwrap();
    assert_eq!(m.faces.len(), 6);
    assert_eq!(m.vertices.len(), 9, "no new point");
    assert_eq!(
        sorted(&m.faces[4].vertices),
        vec![2, 5, 7, 8],
        "first group first"
    );
    assert_eq!(sorted(&m.faces[5].vertices), vec![0, 1, 3, 6]);
    assert!(
        m.attributes.extrude_edge_uses.is_empty(),
        "wound like its neighbours"
    );
    let selection = &e.scene.selection;
    assert_eq!(
        selection.faces.to_vec(),
        vec![4, 5],
        "both new polygons selected"
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(
        e.scene.active().unwrap().mesh.faces.len(),
        4,
        "one undo step"
    );
}

#[test]
fn a_group_of_one_edge_beside_a_chain_makes_nothing() {
    let mut e = grid_with(vec![(2, 5), (5, 8), (7, 8), (0, 1)]);
    let error = e.dispatch(Command::MakePolygon).unwrap_err().to_string();
    assert!(error.contains("three or more edges per group"), "{error}");
    assert_eq!(e.scene.active().unwrap().mesh.faces.len(), 4);
}
