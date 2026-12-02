//! Curve Filled and Make UVs (spec pen-curves-2026-12-02, PC-04, PC-05).
use glam::{DVec2, DVec3};
use operandi_core::curve_edit::{CANT_FILL_OPEN, CurveFill};
use operandi_core::*;

const SQUARE: [DVec3; 4] = [
    DVec3::new(0., 0., 0.),
    DVec3::new(1., 0., 0.),
    DVec3::new(1., 1., 0.),
    DVec3::new(0., 1., 0.),
];

const CURVE: CurveKind = CurveKind::Curve {
    start_control: false,
    end_control: false,
};

fn edit(face: Option<u32>, closed: bool, fill: CurveFill) -> Command {
    Command::SetCurve(Box::new(CurveEdit {
        item: None,
        face,
        points: SQUARE.to_vec(),
        closed,
        kind: CURVE,
        fill,
        label: "Curve Options".into(),
    }))
}

fn filled(fill_face: Option<u32>) -> CurveFill {
    CurveFill {
        filled: true,
        make_uvs: false,
        fill_face,
    }
}

fn mesh(e: &Editor) -> &Mesh {
    &e.scene.active().unwrap().mesh
}

#[test]
fn filled_needs_closed_and_changes_nothing_when_refused() {
    let mut e = Editor::default();
    let err = e.dispatch(edit(None, false, filled(None))).unwrap_err();
    assert_eq!(err.to_string(), CANT_FILL_OPEN);
    assert!(e.scene.active().is_none_or(|i| i.mesh.faces.is_empty()));
}

#[test]
fn a_closed_filled_curve_gets_one_polygon_over_its_points() {
    let mut e = Editor::default();
    e.dispatch(edit(None, true, filled(None))).unwrap();
    let m = mesh(&e);
    // 4 points, 2 polygons: the fill, then the curve (still last).
    assert_eq!((m.vertices.len(), m.faces.len()), (4, 2));
    assert!(!m.is_polyline(0) && m.is_polyline(1));
    assert_eq!(m.faces[0].vertices, m.faces[1].vertices);
    assert_eq!(m.faces[0].vertices, vec![0, 1, 2, 3]);
}

#[test]
fn editing_a_filled_curve_replaces_its_fill_and_undo_brings_it_back() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::new(5., 0., 0.), DVec3::ONE, 0)
        .unwrap()
        .into();
    e.synchronize_identities().unwrap();
    e.dispatch(edit(None, true, filled(None))).unwrap();
    assert_eq!(mesh(&e).faces.len(), 8);
    // Edit again, replacing curve 7 and fill 6.
    e.dispatch(edit(Some(7), true, filled(Some(6)))).unwrap();
    assert_eq!((mesh(&e).vertices.len(), mesh(&e).faces.len()), (12, 8));
    // Filled off: the fill goes and the curve stays.
    let off = CurveFill {
        fill_face: Some(6),
        ..Default::default()
    };
    e.dispatch(edit(Some(7), true, off)).unwrap();
    let m = mesh(&e);
    assert_eq!((m.vertices.len(), m.faces.len()), (12, 7));
    assert!(m.is_polyline(6));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(mesh(&e).faces.len(), 8);
    // A polygon that isn't the fill (here a box side) is never removed.
    e.dispatch(edit(
        Some(7),
        true,
        CurveFill {
            fill_face: Some(0),
            ..Default::default()
        },
    ))
    .unwrap();
    assert_eq!(mesh(&e).faces.len(), 8);
}

fn uvs(m: &Mesh, face: usize) -> Vec<DVec2> {
    m.uv_maps["Texture"][face]
        .iter()
        .map(|uv| uv.unwrap())
        .collect()
}

#[test]
fn make_uvs_runs_v_along_the_curve() {
    let on = CurveFill {
        make_uvs: true,
        ..Default::default()
    };
    // Open: v = i / (n - 1).
    let mut e = Editor::default();
    e.dispatch(edit(None, false, on)).unwrap();
    let v: Vec<f64> = uvs(mesh(&e), 0).iter().map(|uv| uv.y).collect();
    assert_eq!(v, [0., 1. / 3., 2. / 3., 1.]);
    assert!(uvs(mesh(&e), 0).iter().all(|uv| uv.x == 0.));
    // Closed: v = i / n.
    let mut e = Editor::default();
    e.dispatch(edit(None, true, on)).unwrap();
    let v: Vec<f64> = uvs(mesh(&e), 0).iter().map(|uv| uv.y).collect();
    assert_eq!(v, [0., 0.25, 0.5, 0.75]);
    // Filled: the fill polygon is planar, the curve keeps its layout.
    let mut e = Editor::default();
    e.dispatch(edit(None, true, CurveFill { filled: true, ..on }))
        .unwrap();
    let m = mesh(&e);
    assert_eq!(uvs(m, 0), SQUARE.map(|p| p.truncate()).to_vec());
    assert_eq!(uvs(m, 1)[3].y, 0.75);
    // Off: no map.
    let mut e = Editor::default();
    e.dispatch(edit(None, false, CurveFill::default())).unwrap();
    assert!(!mesh(&e).uv_maps.contains_key("Texture"));
}

#[test]
fn filled_curves_save_and_load() {
    let mut e = Editor::default();
    e.dispatch(edit(
        None,
        true,
        CurveFill {
            filled: true,
            make_uvs: true,
            fill_face: None,
        },
    ))
    .unwrap();
    let json = serde_json::to_string(&e.scene).unwrap();
    let back: Scene = serde_json::from_str(&json).unwrap();
    assert_eq!(back, e.scene);
}
