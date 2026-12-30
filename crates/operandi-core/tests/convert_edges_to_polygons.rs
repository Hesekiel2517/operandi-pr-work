//! Convert Selection from edges and points to polygons (spec
//! convert-selection-2026-12-30, CVS-01..12).
//!
//! 1. Two neighboring spokes of a cap give the triangle between them.
//! 2. A polygon needs every corner on a selected edge, not its own edges.
//! 3. The mode always switches and older polygons are replaced.
//! 4. The edges or points stay selected in their own mode.
//! 5. One undo step puts everything back.
use glam::DVec3;
use operandi_core::*;

const CENTER: u32 = 0;
const SIDES: u32 = 8;

fn face(vertices: Vec<u32>) -> Face {
    Face {
        vertices,
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

fn editor(points: Vec<DVec3>, faces: Vec<Vec<u32>>, edges: &[(u32, u32)]) -> Editor {
    let mesh = Mesh {
        vertices: points,
        faces: faces.into_iter().map(face).collect(),
        ..Default::default()
    };
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.synchronize_identities().unwrap();
    e.scene.selection.mode = Mode::Edge;
    e.scene.selection.edges = edges.to_vec().into();
    e
}

fn ring(count: u32, radius: f64, z: f64) -> impl Iterator<Item = DVec3> {
    (0..count).map(move |i| {
        let angle = std::f64::consts::TAU * f64::from(i) / f64::from(count);
        DVec3::new(radius * angle.cos(), radius * angle.sin(), z)
    })
}

/// A cylinder's end: triangles 0..8 round point 0, then the 8 side quads.
fn cap(edges: &[(u32, u32)]) -> Editor {
    let mut points = vec![DVec3::ZERO];
    points.extend(ring(SIDES, 1., 0.));
    points.extend(ring(SIDES, 1., -1.));
    let next = |i: u32| (i + 1) % SIDES;
    let mut faces: Vec<Vec<u32>> = (0..SIDES)
        .map(|i| vec![CENTER, 1 + i, 1 + next(i)])
        .collect();
    faces.extend((0..SIDES).map(|i| vec![1 + next(i), 1 + i, 1 + SIDES + i, 1 + SIDES + next(i)]));
    editor(points, faces, edges)
}

fn spokes(which: impl IntoIterator<Item = u32>) -> Vec<(u32, u32)> {
    which.into_iter().map(|i| (CENTER, 1 + i)).collect()
}

/// 3×3 quads, points numbered row by row.
fn grid(edges: &[(u32, u32)]) -> Editor {
    let points = (0..16)
        .map(|i| DVec3::new(f64::from(i % 4), f64::from(i / 4), 0.))
        .collect();
    let corner = |f: u32| f / 3 * 4 + f % 3;
    let quad = |f| vec![corner(f), corner(f) + 1, corner(f) + 5, corner(f) + 4];
    editor(points, (0..9).map(quad).collect(), edges)
}

fn hexagon(edges: &[(u32, u32)]) -> Editor {
    editor(ring(6, 1., 0.).collect(), vec![(0..6).collect()], edges)
}

/// Converts, and checks Find's count promises the same.
fn polygons(mut e: Editor) -> Vec<u32> {
    let promised = e.conversion_to(Mode::Polygon).made;
    convert(&mut e);
    let faces = e.scene.selection.faces.to_vec();
    assert_eq!(promised, faces.len());
    faces
}

fn convert(e: &mut Editor) {
    let to = SelectionOperation::Convert(Mode::Polygon);
    e.dispatch(Command::Selection(to)).unwrap();
}

#[test]
fn spokes_give_the_triangles_between_them() {
    assert_eq!(polygons(cap(&spokes([0]))), Vec::<u32>::new());
    assert_eq!(polygons(cap(&spokes([2, 3]))), vec![2]);
    assert_eq!(polygons(cap(&spokes([3, 2]))), vec![2]);
    assert_eq!(polygons(cap(&spokes([2, 3, 4]))), vec![2, 3]);
    assert_eq!(polygons(cap(&spokes([1, 4]))), Vec::<u32>::new());
    // All of them: the whole cap, and none of the sides.
    let every: Vec<u32> = (0..SIDES).collect();
    assert_eq!(polygons(cap(&spokes(0..SIDES))), every);
    // The outer ring alone misses the center.
    let outer: Vec<(u32, u32)> = (1..SIDES).map(|i| (i, i + 1)).chain([(1, SIDES)]).collect();
    assert_eq!(polygons(cap(&outer)), Vec::<u32>::new());
}

#[test]
fn a_quad_needs_all_four_corners_covered() {
    // Polygon 4, the middle one: 5, 6, 10, 9.
    let none = Vec::<u32>::new();
    assert_eq!(polygons(grid(&[(5, 6)])), none);
    assert_eq!(polygons(grid(&[(5, 6), (6, 10)])), none);
    assert_eq!(polygons(grid(&[(5, 6), (9, 10)])), vec![4]);
    assert_eq!(polygons(grid(&[(5, 6), (6, 10), (9, 10)])), vec![4]);
    assert_eq!(polygons(grid(&[(5, 6), (6, 10), (9, 10), (5, 9)])), vec![4]);
    // CVS-02: its own edges needn't be selected.
    assert_eq!(
        polygons(grid(&[(4, 5), (2, 6), (10, 11), (9, 13)])),
        vec![4]
    );
}

#[test]
fn a_hexagon_needs_all_six_corners_covered() {
    let none = Vec::<u32>::new();
    assert_eq!(polygons(hexagon(&[(0, 1), (2, 3), (4, 5)])), vec![0]);
    assert_eq!(polygons(hexagon(&[(0, 1), (1, 2), (2, 3)])), none);
    assert_eq!(polygons(hexagon(&[(0, 1), (1, 2), (2, 3), (3, 4)])), none);
}

#[test]
fn the_edges_stay_selected_in_edges_mode() {
    for picked in [spokes([2, 3]), spokes([1, 4])] {
        let mut e = cap(&picked);
        // An older polygon selection is replaced, or emptied.
        e.scene.selection.faces = vec![9].into();
        convert(&mut e);
        assert_eq!(e.scene.selection.mode, Mode::Polygon);
        assert!(!e.scene.selection.faces.contains(&9));
        e.dispatch(Command::Mode(Mode::Edge)).unwrap();
        assert_eq!(e.scene.selection.edges, picked);
    }
}

#[test]
fn one_undo_puts_the_selection_back() {
    let mut e = cap(&spokes([2, 3]));
    let before = e.scene.clone();
    convert(&mut e);
    let after = e.scene.clone();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene, after);
}
