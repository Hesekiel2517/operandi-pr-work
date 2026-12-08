//! Add Next Loop / Add Previous Loop (GitHub #886): Shift+Right / Shift+Left
//! grow a band of loops on their own side of the first selected loop, and
//! take back the other side's loops first when that side has grown.
use glam::DVec3;
use operandi_core::*;

/// Grid4: 4×4 quads in XY; point = row × 5 + column, polygon
/// [a, a+1, a+6, a+5] with a = row × 5 + column.
fn grid4() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let mesh = &mut e.scene.active_mut().unwrap().mesh;
    for y in 0..5 {
        for x in 0..5 {
            mesh.vertices.push(DVec3::new(x as f64, y as f64, 0.));
        }
    }
    for row in 0..4u32 {
        for column in 0..4u32 {
            let a = row * 5 + column;
            mesh.faces.push(Face {
                vertices: vec![a, a + 1, a + 6, a + 5],
                uv: None,
                material: "Default".into(),
                smooth: false,
                part: None,
                material_label: None,
            });
        }
    }
    e
}

fn add(e: &mut Editor, next: bool) -> std::result::Result<(), String> {
    let op = if next {
        SelectionOperation::AddNextLoop
    } else {
        SelectionOperation::AddPreviousLoop
    };
    e.dispatch(Command::Selection(op)).map(|_| ())
}

/// The polygon column at X = 2.5, as Loop leaves it.
fn column_x2(e: &mut Editor) {
    e.scene.selection.mode = Mode::Polygon;
    e.scene.selection.faces = vec![2, 6, 10, 14].into();
}

fn edge_column(x: u32) -> Vec<(u32, u32)> {
    (0..4).map(|row| (row * 5 + x, row * 5 + x + 5)).collect()
}

fn sorted<T: Ord + Clone>(v: &[T]) -> Vec<T> {
    let mut v = v.to_vec();
    v.sort();
    v
}

#[test]
fn add_next_and_previous_grow_a_polygon_band_on_their_own_sides() {
    let mut e = grid4();
    column_x2(&mut e);
    add(&mut e, false).unwrap();
    assert_eq!(e.scene.selection.faces, vec![2, 6, 10, 14, 1, 5, 9, 13]);
    // Previous keeps going out on its side, past the loop it added.
    add(&mut e, false).unwrap();
    assert_eq!(
        e.scene.selection.faces,
        vec![2, 6, 10, 14, 1, 5, 9, 13, 0, 4, 8, 12]
    );
}

/// Sylvain, 2026-12-08: the other key takes back the loops one side
/// grew, outermost first, down to the first loop; then grows its own side.
#[test]
fn the_other_key_unstacks_the_grown_side_back_to_the_first_loop() {
    let mut e = grid4();
    column_x2(&mut e);
    add(&mut e, false).unwrap();
    add(&mut e, false).unwrap();
    add(&mut e, true).unwrap();
    assert_eq!(e.scene.selection.faces, vec![2, 6, 10, 14, 1, 5, 9, 13]);
    add(&mut e, true).unwrap();
    assert_eq!(e.scene.selection.faces, vec![2, 6, 10, 14]);
    add(&mut e, true).unwrap();
    assert_eq!(e.scene.selection.faces, vec![2, 6, 10, 14, 3, 7, 11, 15]);
    add(&mut e, false).unwrap();
    assert_eq!(e.scene.selection.faces, vec![2, 6, 10, 14]);
}

#[test]
fn a_full_side_refuses_and_keeps_the_selection() {
    let mut e = grid4();
    column_x2(&mut e);
    add(&mut e, true).unwrap();
    let before = e.scene.selection.faces.clone();
    let err = add(&mut e, true).unwrap_err();
    assert!(err.contains("already selected"), "{err}");
    assert_eq!(e.scene.selection.faces, before);
}

#[test]
fn add_next_loop_is_one_undo_step() {
    let mut e = grid4();
    column_x2(&mut e);
    add(&mut e, true).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.selection.faces, vec![2, 6, 10, 14]);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.selection.faces, vec![2, 6, 10, 14, 3, 7, 11, 15]);
}

#[test]
fn edge_loops_grow_and_unstack_on_their_own_sides() {
    let mut e = grid4();
    e.scene.selection.mode = Mode::Edge;
    e.scene.selection.edges = edge_column(2).into();
    // Add Next crosses the side plain Next crosses (X=1), Add Previous
    // the other side (X=3), where plain Next and Previous both go to X=1.
    add(&mut e, true).unwrap();
    let edges = e.scene.selection.edges.to_vec();
    assert_eq!(edges[..4], edge_column(2)[..]);
    assert_eq!(sorted(&edges[4..]), edge_column(1));
    // Next again reaches the open border at X=0.
    add(&mut e, true).unwrap();
    let edges = e.scene.selection.edges.to_vec();
    assert!(
        edge_column(0).iter().all(|c| edges.contains(c)),
        "{edges:?}"
    );
    // Previous takes them back, outermost first, then grows X=3.
    add(&mut e, false).unwrap();
    let edges = e.scene.selection.edges.to_vec();
    assert_eq!(sorted(&edges[4..]), edge_column(1));
    add(&mut e, false).unwrap();
    assert_eq!(e.scene.selection.edges.to_vec(), edge_column(2));
    add(&mut e, false).unwrap();
    let edges = e.scene.selection.edges.to_vec();
    assert_eq!(sorted(&edges[4..]), edge_column(3));
}

#[test]
fn points_are_refused() {
    let mut e = grid4();
    e.scene.selection.mode = Mode::Vertex;
    e.scene.selection.vertices = vec![2, 7, 12, 17, 22].into();
    let err = add(&mut e, true).unwrap_err();
    assert!(err.contains("polygon and edge loops"), "{err}");
}

#[test]
fn a_single_polygon_is_refused() {
    let mut e = grid4();
    e.scene.selection.mode = Mode::Polygon;
    e.scene.selection.faces = vec![5].into();
    assert!(add(&mut e, true).is_err());
    assert_eq!(e.scene.selection.faces, vec![5]);
}
