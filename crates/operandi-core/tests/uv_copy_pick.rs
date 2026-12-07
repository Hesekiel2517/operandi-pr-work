//! UV view point picks select single UV copies (#758; spec
//! uv-component-pick-copy UVP-01..08).
use glam::{DVec2, DVec3};
use operandi_core::uv_copy_selection::UvCopyClick;
use operandi_core::{Command, Component, Editor, Face, Mesh, Mode, Parameters, Tool};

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

/// Two quads sharing edge 1-4 with a UV seam there: point 1 has a copy in
/// each quad, (0.5, 0) on the left and (1, 0) on the right.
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

fn editor() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = strip().into();
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    e
}

fn id(e: &Editor) -> u64 {
    e.scene.active().unwrap().id
}

/// Point 1's copy on the left quad (polygon 0, corner 1) or the right one
/// (polygon 1, corner 0).
fn pick(e: &mut Editor, right: bool, replace: bool, remove: bool) {
    let corner = if right { (1, 0) } else { (0, 1) };
    let item = id(e);
    e.dispatch(Command::SelectUvCopy(UvCopyClick {
        item,
        point: 1,
        corners: vec![corner],
        replace,
        remove,
    }))
    .unwrap();
}

fn picked(e: &Editor) -> Vec<(u32, u32)> {
    let sel = &e.scene.selection;
    sel.uv_copy_picks()
        .and_then(|m| m.get(&1))
        .map(|c| c.iter().copied().collect())
        .unwrap_or_default()
}

fn uv(e: &Editor, f: usize, c: usize) -> DVec2 {
    e.scene.active().unwrap().mesh.uv_maps["Texture"][f][c].unwrap()
}

fn uv_move(e: &mut Editor, by: DVec2) {
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    e.dispatch(Command::UvToolSpace(Some(None))).unwrap();
    let mut params: Parameters = e.session.live.as_ref().unwrap().params.clone();
    params.delta = DVec3::new(by.x, by.y, 0.);
    e.dispatch(Command::Preview(params)).unwrap();
    e.dispatch(Command::Drop).unwrap();
}

#[test]
fn uvp01_a_uv_pick_selects_one_copy_and_the_3d_point() {
    let mut e = editor();
    pick(&mut e, true, true, false);
    assert_eq!(
        e.scene
            .selection
            .vertices
            .iter()
            .copied()
            .collect::<Vec<_>>(),
        [1]
    );
    assert_eq!(picked(&e), [(1, 0)]);
}

#[test]
fn uvp08_tools_move_only_the_picked_copy() {
    let mut e = editor();
    pick(&mut e, true, true, false);
    uv_move(&mut e, DVec2::new(0.1, 0.));
    assert!((uv(&e, 1, 0) - DVec2::new(1.1, 0.)).length() < 1e-9);
    assert!(
        (uv(&e, 0, 1) - DVec2::new(0.5, 0.)).length() < 1e-9,
        "other copy stays"
    );
}

#[test]
fn uvp02_a_3d_pick_selects_every_copy() {
    let mut e = editor();
    pick(&mut e, true, true, false);
    let item = id(&e);
    e.dispatch(Command::Select {
        item,
        hit: Component::Vertex(1),
        replace: true,
        remove: false,
    })
    .unwrap();
    assert!(e.scene.selection.uv_copy_picks().is_none());
    uv_move(&mut e, DVec2::new(0.1, 0.));
    assert!((uv(&e, 1, 0) - DVec2::new(1.1, 0.)).length() < 1e-9);
    assert!((uv(&e, 0, 1) - DVec2::new(0.6, 0.)).length() < 1e-9);
}

#[test]
fn uvp04_05_shift_adds_and_ctrl_removes_a_copy() {
    let mut e = editor();
    pick(&mut e, true, true, false);
    pick(&mut e, false, false, false);
    assert_eq!(picked(&e), [(0, 1), (1, 0)]);
    pick(&mut e, true, false, true);
    assert_eq!(picked(&e), [(0, 1)]);
    pick(&mut e, false, false, true);
    assert!(e.scene.selection.vertices.is_empty(), "last copy gone");
}

#[test]
fn uvp06_copy_picks_and_3d_picks_stay_separate() {
    let mut e = editor();
    pick(&mut e, true, true, false);
    let item = id(&e);
    // A 3D pick of another point keeps point 1's copy pick.
    e.dispatch(Command::Select {
        item,
        hit: Component::Vertex(0),
        replace: false,
        remove: false,
    })
    .unwrap();
    assert_eq!(picked(&e), [(1, 0)]);
    // UVP-Q03 (provisional): Ctrl on one copy of a point selected whole
    // leaves it whole.
    e.dispatch(Command::Select {
        item,
        hit: Component::Vertex(1),
        replace: false,
        remove: false,
    })
    .unwrap();
    pick(&mut e, true, false, true);
    assert!(e.scene.selection.vertices.contains(&1));
    assert!(picked(&e).is_empty(), "selected whole");
}

#[test]
fn each_pick_is_one_undo_step_and_bad_corners_are_refused() {
    let mut e = editor();
    let steps = e.history.undo.len();
    pick(&mut e, true, true, false);
    assert_eq!(e.history.undo.len(), steps + 1);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.selection.vertices.is_empty());
    let item = id(&e);
    let bad = UvCopyClick {
        item,
        point: 1,
        corners: vec![(1, 1)],
        replace: true,
        remove: false,
    };
    assert!(e.dispatch(Command::SelectUvCopy(bad)).is_err());
}

#[test]
fn a_selection_change_that_ignores_copies_selects_points_whole() {
    let mut e = editor();
    pick(&mut e, true, true, false);
    e.scene.selection.vertices = vec![1, 2].into();
    assert!(e.scene.selection.uv_copy_picks().is_none());
}
