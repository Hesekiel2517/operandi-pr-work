//! UV map list Paste follows the selection (#750; spec
//! uv-component-pick-copy UVM-01..07).
use glam::{DVec2, DVec3};
use operandi_core::uv_maps::UvMapEdit;
use operandi_core::{Command, Editor, Face, Mesh, Mode};

type Rows = Vec<Vec<Option<DVec2>>>;

fn face(v: &[u32]) -> Face {
    Face {
        vertices: v.to_vec(),
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    }
}

fn p(u: f64, v: f64) -> Option<DVec2> {
    Some(DVec2::new(u, v))
}

/// Two quads sharing edge 1-4. "Texture" has a seam there: the left quad
/// holds the shared values, the right quad has its own values at 1 and 4
/// (one UV copy each side) and the shared values of 2 and 5.
fn strip() -> Mesh {
    let mut m = Mesh {
        vertices: vec![
            DVec3::new(0., 0., 0.),
            DVec3::new(1., 0., 0.),
            DVec3::new(2., 0., 0.),
            DVec3::new(0., 0., 1.),
            DVec3::new(1., 0., 1.),
            DVec3::new(2., 0., 1.),
        ],
        faces: vec![face(&[0, 1, 4, 3]), face(&[1, 2, 5, 4])].into(),
        ..Default::default()
    };
    m.uv_maps.insert(
        "Texture".into(),
        vec![
            vec![p(0., 0.), p(0.5, 0.), p(0.5, 0.5), p(0., 0.5)],
            vec![p(1., 0.), p(1.5, 0.), p(1.5, 0.5), p(1., 0.5)],
        ],
    );
    m
}

fn editor_with(mesh: Mesh) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.dispatch(Command::Mode(Mode::Polygon)).unwrap();
    e
}

fn rows(e: &Editor, map: &str) -> Rows {
    e.scene.active().unwrap().mesh.uv_maps[map].clone()
}

fn set_rows(e: &mut Editor, map: &str, rows: Rows) {
    let item = e.scene.active_mut().unwrap();
    let mut mesh = (*item.mesh).clone();
    mesh.uv_maps.insert(map.into(), rows);
    item.mesh = mesh.into();
}

/// Copy "Texture" and add an empty "Target" to paste into.
fn copied() -> Editor {
    let mut e = editor_with(strip());
    e.dispatch(Command::UvMap(UvMapEdit::Copy("Texture".into())))
        .unwrap();
    e.dispatch(Command::UvMap(UvMapEdit::New(Some("Target".into()))))
        .unwrap();
    e
}

fn paste(e: &mut Editor) {
    e.dispatch(Command::UvMap(UvMapEdit::Paste("Target".into())))
        .unwrap();
}

fn count(rows: &Rows) -> usize {
    rows.iter().flatten().filter(|uv| uv.is_some()).count()
}

#[test]
fn uvm01_nothing_selected_pastes_the_whole_map() {
    let mut e = copied();
    paste(&mut e);
    assert_eq!(rows(&e, "Target"), rows(&e, "Texture"));
}

#[test]
fn uvm02a_selected_polygons_take_their_corners_and_map_empty_ones() {
    let mut e = copied();
    e.scene.selection.faces = vec![1].into();
    paste(&mut e);
    let got = rows(&e, "Target");
    assert_eq!(
        got[1],
        rows(&e, "Texture")[1],
        "UVM-04: the polygon is mapped"
    );
    assert_eq!(got[0], vec![None; 4], "the unselected polygon stays empty");
}

#[test]
fn uvm02b_a_selected_point_takes_every_uv_copy() {
    let mut e = copied();
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    e.scene.selection.vertices = vec![1].into();
    paste(&mut e);
    let got = rows(&e, "Target");
    assert_eq!(got[0][1], p(0.5, 0.), "shared copy");
    assert_eq!(got[1][0], p(1., 0.), "seam copy");
    assert_eq!(count(&got), 2);
}

#[test]
fn uvm02c_a_selected_edge_takes_both_end_points() {
    let mut e = copied();
    e.dispatch(Command::Mode(Mode::Edge)).unwrap();
    e.scene.selection.edges = vec![(1, 4)].into();
    paste(&mut e);
    let got = rows(&e, "Target");
    assert_eq!(count(&got), 4);
    assert_eq!(got[0][2], p(0.5, 0.5));
    assert_eq!(got[1][3], p(1., 0.5));
}

#[test]
fn uvm03_a_shared_value_drags_unselected_neighbours_along() {
    let mut e = copied();
    set_rows(&mut e, "Target", vec![vec![p(0.5, 0.5); 4]; 2]);
    e.scene.selection.faces = vec![0].into();
    paste(&mut e);
    let got = rows(&e, "Target");
    assert_eq!(got[0], rows(&e, "Texture")[0]);
    // Points 1 and 4 got their shared values; the right quad used the
    // target's shared values there, so its corners follow (they stretch).
    assert_eq!(got[1][0], p(0.5, 0.));
    assert_eq!(got[1][3], p(0.5, 0.5));
    // Points 2 and 5 weren't pasted.
    assert_eq!(got[1][1], p(0.5, 0.5));
    assert_eq!(got[1][2], p(0.5, 0.5));
}

#[test]
fn uvm03_seam_copies_in_the_target_stay_put() {
    let mut e = copied();
    // Target with its own seam: the right quad's values at 1 and 4 differ
    // from the shared ones, so they don't follow.
    let target = vec![vec![p(0.2, 0.2); 4], vec![p(0.9, 0.9); 4]];
    set_rows(&mut e, "Target", target);
    e.scene.selection.faces = vec![0].into();
    paste(&mut e);
    assert_eq!(rows(&e, "Target")[1], vec![p(0.9, 0.9); 4]);
}

#[test]
fn uvm05_values_missing_from_the_clipboard_leave_the_target_alone() {
    let mut e = editor_with(strip());
    let mut source = rows(&e, "Texture");
    source[1] = vec![None; 4];
    set_rows(&mut e, "Part", source);
    e.dispatch(Command::UvMap(UvMapEdit::Copy("Part".into())))
        .unwrap();
    let full = vec![vec![p(0.7, 0.7); 4]; 2];
    set_rows(&mut e, "Target", full);
    paste(&mut e);
    let got = rows(&e, "Target");
    assert_eq!(got[0], rows(&e, "Texture")[0]);
    assert_eq!(got[1][1], p(0.7, 0.7), "no value copied: kept");
    assert_eq!(got[1][2], p(0.7, 0.7));
}

#[test]
fn uvm07_paste_is_one_undo_step() {
    let mut e = copied();
    e.scene.selection.faces = vec![1].into();
    let steps = e.history.undo.len();
    paste(&mut e);
    assert_eq!(e.history.undo.len(), steps + 1);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(count(&rows(&e, "Target")), 0);
}
