//! Clear on a vertex map follows the selection (rules CUM-01..11), on the
//! rules' 4 × 4 grid of quads: 25 points, 64 corners, every one filled.
use glam::{DVec2, DVec3, DVec4};
use operandi_core::*;
use serde_json::json;

/// Quad `column`, `row` of the grid.
fn quad(column: usize, row: usize) -> u32 {
    (row * 4 + column) as u32
}

/// Point `column`, `row` of the grid.
fn point(column: u32, row: u32) -> u32 {
    row * 5 + column
}

/// The grid with every point in weight map W, colour map C and morph M,
/// and every corner in UV map Texture.
fn grid_mesh() -> Mesh {
    let mut mesh = Mesh {
        vertices: (0..25)
            .map(|v| DVec3::new(f64::from(v % 5), 0., f64::from(v / 5)))
            .collect(),
        faces: (0..16)
            .map(|f| {
                let (c, r) = (f % 4, f / 4);
                Face {
                    vertices: vec![
                        point(c, r),
                        point(c, r + 1),
                        point(c + 1, r + 1),
                        point(c + 1, r),
                    ],
                    uv: None,
                    material: "Default".into(),
                    smooth: false,
                    part: None,
                    material_label: None,
                }
            })
            .collect(),
        ..Default::default()
    };
    let uvs = (mesh.faces.iter())
        .map(|f| {
            let at = |&v: &u32| Some(DVec2::new(f64::from(v % 5), f64::from(v / 5)) / 4.);
            f.vertices.iter().map(at).collect()
        })
        .collect();
    mesh.uv_maps.insert("Texture".into(), uvs);
    let a = &mut *mesh.attributes;
    a.point_weights
        .insert("W".into(), (0..25).map(|v| (v, 0.7)).collect());
    a.point_colors.insert(
        "C".into(),
        (0..25).map(|v| (v, DVec4::new(1., 0., 0., 1.))).collect(),
    );
    a.relative_morphs.insert(
        "M".into(),
        (0..25).map(|v| (v, DVec3::new(0., 0.1, 0.))).collect(),
    );
    mesh
}

fn grid() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = grid_mesh().into();
    e.synchronize_identities().unwrap();
    e.history.undo.clear();
    e
}

fn mesh(e: &Editor) -> &Mesh {
    &e.scene.active().unwrap().mesh
}

fn clear(e: &mut Editor, kind: &str, name: &str) -> Result<()> {
    let args = json!({"row": format!("vertices.map:{kind}:{name}")});
    command_exec::run(e, "operandi.statistics.clear", args.as_object().unwrap()).map(|_| ())
}

fn select_points(e: &mut Editor, points: &[u32]) {
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    e.scene.selection.vertices = points.to_vec().into();
}

fn select_polygons(e: &mut Editor, faces: &[u32]) {
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e.scene.selection.faces = faces.to_vec().into();
}

/// How many values weight map W, colour map C and morph M hold on points.
fn point_values(e: &Editor) -> [usize; 3] {
    let a = &mesh(e).attributes;
    [
        a.point_weights["W"].len(),
        a.point_colors["C"].len(),
        a.relative_morphs["M"].len(),
    ]
}

fn uv_corners(m: &Mesh) -> usize {
    m.uv_maps["Texture"].iter().flatten().flatten().count()
}

fn clear_point_maps(e: &mut Editor) {
    for (kind, name) in [("weight", "W"), ("color", "C"), ("morph", "M")] {
        clear(e, kind, name).unwrap();
    }
}

/// CUM-04, CUM-05 and the rules' table: 3 points, two of them next to each
/// other, take 12 corners with them.
#[test]
fn selected_points_lose_their_values_and_every_corner_there() {
    let mut e = grid();
    select_points(&mut e, &[point(1, 1), point(2, 1), point(3, 3)]);
    clear_point_maps(&mut e);
    assert_eq!(point_values(&e), [22, 22, 22]);
    assert!(!mesh(&e).attributes.point_weights["W"].contains_key(&point(1, 1)));
    clear(&mut e, "uv", "Texture").unwrap();
    assert_eq!(uv_corners(mesh(&e)), 52);
}

/// CUM-04, CUM-06: 2 polygons that share an edge: 6 points, 8 corners. The
/// colour stays on the neighbours as their own.
#[test]
fn selected_polygons_lose_only_their_own_corners() {
    let mut e = grid();
    select_polygons(&mut e, &[quad(1, 1), quad(2, 1)]);
    clear_point_maps(&mut e);
    assert_eq!(point_values(&e), [19, 19, 19]);
    clear(&mut e, "uv", "Texture").unwrap();
    let uvs = &mesh(&e).uv_maps["Texture"];
    assert_eq!(uv_corners(mesh(&e)), 56);
    assert!(uvs[quad(1, 1) as usize].iter().all(Option::is_none));
    assert!(uvs[quad(1, 0) as usize].iter().all(Option::is_some));
    let own = &mesh(&e).attributes.corner_colors["C"];
    assert!(own[quad(1, 1) as usize].iter().all(Option::is_none));
    // Quad (1, 0) shares the edge between points (1, 1) and (2, 1).
    assert_eq!(own[quad(1, 0) as usize].iter().flatten().count(), 2);
}

/// CUM-07: an edge's two ends, and on corners only the polygons that have
/// the edge.
#[test]
fn a_selected_edge_clears_the_polygons_that_have_it() {
    let mut e = grid();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    let edge = (point(2, 2), point(3, 2));
    e.scene.selection.edges = vec![edge].into();
    clear(&mut e, "weight", "W").unwrap();
    assert_eq!(point_values(&e)[0], 23);
    clear(&mut e, "uv", "Texture").unwrap();
    assert_eq!(uv_corners(mesh(&e)), 60);
    let uvs = &mesh(&e).uv_maps["Texture"];
    for f in [quad(2, 1), quad(2, 2)] {
        assert_eq!(uvs[f as usize].iter().flatten().count(), 2);
    }
}

/// CUM-02, CUM-03, CUM-11: nothing selected in the current mode empties
/// the map, whatever another mode left selected. The map stays, one undo
/// step brings it back and the selection stays.
#[test]
fn nothing_selected_in_this_mode_empties_the_whole_map() {
    for mode in [Mode::Polygon, Mode::Item] {
        let mut e = grid();
        select_points(&mut e, &[0, 1, 2]);
        e.dispatch(Command::Mode(mode)).unwrap();
        e.scene.selection.vertices = vec![0, 1, 2].into();
        let full = mesh(&e).clone();
        let steps = e.history.undo.len();
        clear(&mut e, "weight", "W").unwrap();
        assert_eq!(point_values(&e)[0], 0, "{mode:?}");
        clear(&mut e, "uv", "Texture").unwrap();
        assert_eq!(uv_corners(mesh(&e)), 0);
        assert_eq!(e.history.undo.len(), steps + 2);
        assert_eq!(e.scene.selection.vertices.len(), 3);
        e.dispatch(Command::Undo).unwrap();
        e.dispatch(Command::Undo).unwrap();
        assert!(*mesh(&e) == full);
    }
}

/// CUM-08: a selection on one of two active meshes leaves the other alone.
#[test]
fn a_mesh_without_a_selection_keeps_its_values() {
    let mut e = grid();
    let first = e.scene.active().unwrap().id;
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = grid_mesh().into();
    e.synchronize_identities().unwrap();
    e.scene.selection.also = vec![first].into();
    select_points(&mut e, &[4]);
    let weights = |e: &Editor| {
        let count = |id| e.scene.item(id).unwrap().mesh.attributes.point_weights["W"].len();
        (count(e.scene.active().unwrap().id), count(first))
    };
    clear(&mut e, "weight", "W").unwrap();
    assert_eq!(weights(&e), (24, 25));
    e.scene.selection.vertices = Vec::new().into();
    clear(&mut e, "weight", "W").unwrap();
    assert_eq!(weights(&e), (0, 0));
}

/// CUM-09: only points whose polygons are all hidden keep their values.
#[test]
fn hidden_polygons_keep_the_points_nothing_else_uses() {
    let mut e = grid();
    let hidden = [quad(0, 0), quad(1, 0), quad(0, 1), quad(1, 1)];
    e.scene.active_mut().unwrap().elements.hidden.faces = hidden.into_iter().collect();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    clear(&mut e, "weight", "W").unwrap();
    assert_eq!(point_values(&e)[0], 4);
    clear(&mut e, "uv", "Texture").unwrap();
    // The corner point has one corner, the two beside it two, the inner four.
    assert_eq!(uv_corners(mesh(&e)), 9);
}
