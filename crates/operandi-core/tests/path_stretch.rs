//! Start, End and Slide for the path tools (EC-21, provisional EC-Q6):
//! only a stretch of the path is used, as fractions of its length.
use glam::DVec3;
use operandi_core::curve_ops::{CurveExtrudeOp, PathOp};
use operandi_core::path_tools::{PathKind, PathStretch, PathTool, sections};
use operandi_core::*;
use serde_json::json;

use crate::mesh_stack_tools::{add, with_base};

/// A straight 2 m path up +Y through three points, of `kind`.
fn straight(kind: PathKind) -> PathTool {
    let mut t = PathTool::default();
    t.curve.kind = kind;
    t.curve.points = vec![DVec3::ZERO, DVec3::Y, DVec3::new(0., 2., 0.)];
    t.curve.by_length = true;
    t.steps.number = 4;
    t
}

fn stretch(start: f64, end: f64, slide: f64) -> PathStretch {
    PathStretch { start, end, slide }
}

fn ys(t: &PathTool, sweep: bool) -> Vec<f64> {
    sections(t, sweep)
        .unwrap()
        .iter()
        .map(|s| s.position.y)
        .collect()
}

fn close(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
}

#[test]
fn the_whole_stretch_is_the_path_as_before() {
    let t = straight(PathKind::Curve);
    assert_eq!(t.curve.stretch, stretch(0., 1., 0.));
    assert!(close(&ys(&t, true), &[0., 0.5, 1., 1.5, 2.]));
}

#[test]
fn start_and_end_keep_that_part_of_the_path_and_steps_fill_it() {
    let mut t = straight(PathKind::Curve);
    t.curve.stretch = stretch(0.25, 0.75, 0.);
    assert!(close(&ys(&t, true), &[0.5, 0.75, 1., 1.25, 1.5]));
    // A clone's Number copies both ends on, as over the whole path.
    assert!(close(&ys(&t, false), &[0.5, 5. / 6., 7. / 6., 1.5]));
}

#[test]
fn slide_moves_the_stretch_and_stops_at_the_path_end() {
    let mut t = straight(PathKind::Curve);
    t.curve.stretch = stretch(0., 0.5, 0.25);
    assert!(close(&ys(&t, true), &[0.5, 0.75, 1., 1.25, 1.5]));
    // Past the end it shortens rather than wrapping round.
    t.curve.stretch = stretch(0., 0.5, 0.75);
    assert!(close(&ys(&t, true), &[1.5, 1.625, 1.75, 1.875, 2.]));
}

#[test]
fn a_stretch_with_no_length_is_an_error() {
    let mut t = straight(PathKind::Curve);
    for s in [
        stretch(0.6, 0.4, 0.),
        stretch(0.5, 0.5, 0.),
        stretch(0., 0.5, 1.),
        stretch(f64::NAN, 1., 0.),
    ] {
        t.curve.stretch = s;
        assert!(sections(&t, true).is_err(), "{s:?}");
    }
}

#[test]
fn automatic_steps_keep_the_stretch_ends() {
    let mut t = straight(PathKind::Curve);
    t.steps.automatic = true;
    t.curve.stretch = stretch(0.25, 0.75, 0.);
    let y = ys(&t, true);
    assert!((y[0] - 0.5).abs() < 1e-6, "{y:?}");
    assert!((y[y.len() - 1] - 1.5).abs() < 1e-6, "{y:?}");
}

#[test]
fn a_pen_stretch_starts_and_ends_between_points() {
    // An L: 1 m up, then 1 m along +X.
    let mut t = PathTool::default();
    t.curve.kind = PathKind::Pen;
    t.curve.points = vec![DVec3::ZERO, DVec3::Y, DVec3::new(1., 1., 0.)];
    t.curve.stretch = stretch(0.25, 0.75, 0.);
    let s = sections(&t, true).unwrap();
    let p: Vec<DVec3> = s.iter().map(|s| s.position).collect();
    assert_eq!(p.len(), 3, "{p:?}");
    assert!(p[0].distance(DVec3::new(0., 0.5, 0.)) < 1e-9);
    assert!(p[1].distance(DVec3::Y) < 1e-9, "the corner is kept");
    assert!(p[2].distance(DVec3::new(0.5, 1., 0.)) < 1e-9);
    assert!(s[0].tangent.distance(DVec3::Y) < 1e-9);
    assert!(s[2].tangent.distance(DVec3::X) < 1e-9);
}

#[test]
fn a_stretch_of_a_closed_path_is_an_open_run() {
    // A 1 m square, closed: 4 m round.
    let mut t = PathTool::default();
    t.curve.kind = PathKind::Pen;
    t.curve.closed = true;
    t.curve.points = vec![
        DVec3::ZERO,
        DVec3::Y,
        DVec3::new(1., 1., 0.),
        DVec3::new(1., 0., 0.),
    ];
    t.curve.stretch = stretch(0., 0.5, 0.);
    let p: Vec<DVec3> = sections(&t, true)
        .unwrap()
        .iter()
        .map(|s| s.position)
        .collect();
    assert_eq!(p.len(), 3, "{p:?}");
    assert!(p[2].distance(DVec3::new(1., 1., 0.)) < 1e-9);
}

#[test]
fn ops_saved_before_the_stretch_load_as_the_whole_path() {
    let op = CurveExtrudeOp::default().0;
    let mut saved = serde_json::to_value(&op).unwrap();
    for key in ["start", "end", "slide"] {
        saved.as_object_mut().unwrap().remove(key);
    }
    let back: PathOp = serde_json::from_value(saved).unwrap();
    assert_eq!(back, op);
    assert_eq!((back.start, back.end, back.slide), (0., 1., 0.));
}

/// A 0.2 m quad facing +Y at the origin.
fn quad() -> Mesh {
    let h = 0.1;
    let mut m = Mesh {
        vertices: vec![
            DVec3::new(-h, 0., -h),
            DVec3::new(-h, 0., h),
            DVec3::new(h, 0., h),
            DVec3::new(h, 0., -h),
        ],
        ..Default::default()
    };
    m.faces.push(Face {
        vertices: vec![0, 1, 2, 3],
        uv: None,
        material: "M".into(),
        smooth: false,
        part: None,
        material_label: None,
    });
    m
}

#[test]
fn ec21_the_live_op_sweeps_only_the_stretch_of_its_path_item() {
    let (mut e, id) = with_base(quad());
    e.scene.new_mesh().unwrap();
    let c = e.scene.items.last().unwrap().id;
    let points = Mesh {
        vertices: vec![DVec3::ZERO, DVec3::Y, DVec3::new(0., 2., 0.)],
        ..Default::default()
    };
    let made = curve_commands::make_curve(&points, &[0, 1, 2], false)
        .unwrap()
        .0;
    e.scene.item_mut(c).unwrap().mesh = made.into();
    let op = add(
        &mut e,
        id,
        "curve.extrude.item",
        json!({ "curveItem": c, "number": 4, "auto": false, "byLength": true,
                "start": 0.25, "end": 0.75 }),
    );
    let shown = |e: &Editor| {
        let s = e.evaluated(evaluate::Purpose::Final);
        s.item(id).unwrap().mesh.open().clone()
    };
    let span = |m: &Mesh| {
        let y = m.vertices.iter().map(|v| v.y);
        (
            y.clone().fold(f64::INFINITY, f64::min),
            y.fold(f64::NEG_INFINITY, f64::max),
        )
    };
    // Start at Source (the op's value): the stretch's start sits on the
    // quad, so the sweep runs 1 m up from it.
    let (lo, hi) = span(&shown(&e));
    assert!(lo.abs() < 1e-6 && (hi - 1.).abs() < 1e-6, "{lo} {hi}");
    // A longer stretch re-runs it; undo puts it back.
    let values = json!({ "end": 1. }).as_object().unwrap().clone();
    e.dispatch(Command::MeshOpSet { op, values }).unwrap();
    let (_, hi) = span(&shown(&e));
    assert!((hi - 1.5).abs() < 1e-6, "{hi}");
    e.dispatch(Command::Undo).unwrap();
    let (_, hi) = span(&shown(&e));
    assert!((hi - 1.).abs() < 1e-6, "{hi}");
}
