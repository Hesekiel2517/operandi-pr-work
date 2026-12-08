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

#[test]
fn polygon_border_does_not_bounce_inward() {
    let mut e = grid4();
    e.scene.selection.mode = Mode::Polygon;
    let border = vec![3, 7, 11, 15];
    e.scene.selection.faces = border.clone().into();
    assert!(add(&mut e, true).unwrap_err().contains("open border"));
    assert_eq!(e.scene.selection.faces, border);
    add(&mut e, false).unwrap();
    assert_eq!(e.scene.selection.faces, vec![3, 7, 11, 15, 2, 6, 10, 14]);
    add(&mut e, true).unwrap();
    assert_eq!(e.scene.selection.faces, border);
}

#[test]
fn edge_border_has_one_inward_direction() {
    let mut e = grid4();
    e.scene.selection.mode = Mode::Edge;
    let border = edge_column(0);
    e.scene.selection.edges = border.clone().into();
    assert!(add(&mut e, true).is_err());
    assert_eq!(e.scene.selection.edges, border);
    add(&mut e, false).unwrap();
    assert_eq!(sorted(&e.scene.selection.edges[4..]), edge_column(1));
    add(&mut e, true).unwrap();
    assert_eq!(e.scene.selection.edges, border);
}

#[test]
fn disconnected_second_pick_does_not_redirect_the_polygon_band() {
    let mut e = grid4();
    e.scene.selection.mode = Mode::Polygon;
    let start = vec![2, 0, 6, 10, 14];
    e.scene.selection.faces = start.clone().into();
    add(&mut e, true).unwrap();
    assert_eq!(
        e.scene.selection.faces,
        [start.clone(), vec![3, 7, 11, 15]].concat()
    );
    add(&mut e, false).unwrap();
    assert_eq!(e.scene.selection.faces, start);
}

#[test]
fn edge_step_refuses_a_non_manifold_crossing() {
    let mut e = grid4();
    e.scene.selection.mode = Mode::Edge;
    let start = edge_column(2);
    e.scene.selection.edges = start.clone().into();
    let mesh = &mut e.scene.active_mut().unwrap().mesh;
    let mut extra = mesh.faces[0].clone();
    extra.vertices = vec![1, 6, 20];
    mesh.faces.push(extra);
    // The native mesh records intentional exceptional edge uses.
    mesh.attributes
        .extrude_edge_uses
        .insert("1:6".into(), vec![[0, 1, 6], [1, 6, 1], [16, 1, 6]]);
    mesh.validate().unwrap();

    let error = add(&mut e, true).unwrap_err();
    assert!(error.contains("non-manifold"), "{error}");
    assert_eq!(e.scene.selection.edges, start);
}

/// Four loops along and around a torus. The commands only read its topology.
fn torus4() -> Editor {
    let mut e = grid4();
    let mesh = &mut e.scene.active_mut().unwrap().mesh;
    let point = |row: u32, col: u32| (row % 4) * 4 + col % 4;
    mesh.vertices = (0..16)
        .map(|i| {
            let angle = std::f64::consts::TAU / 4.;
            let (sin_row, cos_row) = (f64::from(i / 4) * angle).sin_cos();
            let (sin_col, cos_col) = (f64::from(i % 4) * angle).sin_cos();
            let radius = 2. + cos_row;
            DVec3::new(radius * cos_col, radius * sin_col, sin_row)
        })
        .collect();
    for row in 0..4 {
        for col in 0..4 {
            mesh.faces[(row * 4 + col) as usize].vertices = vec![
                point(row, col),
                point(row, col + 1),
                point(row + 1, col + 1),
                point(row + 1, col),
            ];
        }
    }
    e
}

#[test]
fn a_closed_polygon_band_keeps_its_direction_after_reopen() {
    for next in [true, false] {
        let mut e = torus4();
        column_x2(&mut e);
        add(&mut e, next).unwrap();
        add(&mut e, next).unwrap();
        let before_last = e.scene.selection.faces.clone();
        add(&mut e, next).unwrap();
        let full = e.scene.selection.faces.clone();
        assert_eq!(full.len(), 16);

        let saved = persistence::encode(&e.scene).unwrap();
        e.scene = persistence::decode(&saved).unwrap();
        assert!(add(&mut e, next).is_err());
        assert_eq!(e.scene.selection.faces, full);
        add(&mut e, !next).unwrap();
        assert_eq!(e.scene.selection.faces, before_last);
    }
}

#[test]
fn a_closed_edge_band_unstacks_from_the_last_added_loop() {
    let mut e = torus4();
    e.scene.selection.mode = Mode::Edge;
    e.scene.selection.edges = vec![(2, 6), (6, 10), (10, 14), (2, 14)].into();
    add(&mut e, true).unwrap();
    add(&mut e, true).unwrap();
    let before_last = e.scene.selection.edges.clone();
    add(&mut e, true).unwrap();
    let full = e.scene.selection.edges.clone();
    assert_eq!(full.len(), 16);

    assert!(add(&mut e, true).is_err());
    assert_eq!(e.scene.selection.edges, full);
    add(&mut e, false).unwrap();
    assert_eq!(e.scene.selection.edges, before_last);
}

#[test]
fn growing_and_unstacking_preserves_the_order_of_mirrored_picks() {
    let mut e = grid4();
    column_x2(&mut e);
    let symmetry = Symmetry {
        offset: 2.,
        ..Symmetry::x()
    };
    e.dispatch(Command::Symmetry(symmetry)).unwrap();
    e.dispatch(Command::SelectSymmetrical).unwrap();
    let start = e.scene.selection.faces.clone();
    assert_eq!(start.len(), 8);

    add(&mut e, true).unwrap();
    assert_eq!(e.scene.selection.faces.len(), 16);
    assert_eq!(&e.scene.selection.faces[..start.len()], &start[..]);
    add(&mut e, false).unwrap();
    assert_eq!(e.scene.selection.faces, start);
}

#[test]
fn a_hidden_polygon_refuses_growth_without_leaving_a_partial_band() {
    let mut e = grid4();
    column_x2(&mut e);
    e.scene
        .active_mut()
        .unwrap()
        .elements
        .hidden
        .faces
        .insert(7);
    let start = e.scene.selection.clone();
    let undo = e.history.undo.len();
    assert!(add(&mut e, true).unwrap_err().contains("hidden geometry"));
    assert_eq!(e.scene.selection, start);
    assert_eq!(e.history.undo.len(), undo);
    add(&mut e, false).unwrap();
    assert_eq!(e.scene.selection.faces.len(), 8);
}

#[test]
fn a_locked_mirrored_edge_refuses_growth_on_both_sides() {
    let mut e = grid4();
    let symmetry = Symmetry {
        offset: 2.,
        ..Symmetry::x()
    };
    e.dispatch(Command::Symmetry(symmetry)).unwrap();
    e.scene.selection.mode = Mode::Edge;
    e.scene.selection.edges = edge_column(2).into();
    e.scene
        .active_mut()
        .unwrap()
        .elements
        .locked
        .edges
        .insert((3, 8));
    let start = e.scene.selection.clone();
    assert!(add(&mut e, true).unwrap_err().contains("locked"));
    assert_eq!(e.scene.selection, start);
}
