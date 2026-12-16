//! Create Polygons and Curve To Bezier as Mesh Stack ops
//! (meshops-full-pass 2026-12-16, GAPS C-medium). Readings are provisional
//! (CPO-Q1, CTB-Q1).
use crate::mesh_stack_tools::{add, cube, ok, with_base};
use glam::DVec3;
use operandi_core::*;
use serde_json::json;

fn square() -> Vec<DVec3> {
    vec![
        DVec3::ZERO,
        DVec3::new(1., 0., 0.),
        DVec3::new(1., 0., 1.),
        DVec3::new(0., 0., 1.),
    ]
}

/// A mesh of one element through `points`, drawn as `curve`.
fn one_curve(points: &[DVec3], closed: bool, curve: CurveKind) -> Mesh {
    let mut m = Mesh {
        vertices: points.to_vec(),
        ..Default::default()
    };
    m.faces.push(Face {
        vertices: (0..points.len() as u32).collect(),
        uv: None,
        material: "M".into(),
        smooth: false,
        part: None,
        material_label: None,
    });
    m.attributes.representations = vec![PolygonRepresentation::Polyline { closed, curve }];
    m.validate().unwrap();
    m
}

fn smooth_curve() -> CurveKind {
    CurveKind::Curve {
        start_control: false,
        end_control: false,
    }
}

fn rep(m: &Mesh, f: usize) -> PolygonRepresentation {
    m.attributes
        .representations
        .get(f)
        .copied()
        .unwrap_or(PolygonRepresentation::Face)
}

#[test]
fn create_polygons_fills_the_loose_points() {
    let loose = Mesh {
        vertices: square(),
        ..Default::default()
    };
    let (mut e, id) = with_base(loose.clone());
    add(&mut e, id, "pmodel.createPolygons", json!({}));
    let m = ok(&e, id);
    assert_eq!(m.faces.len(), 1);
    assert_eq!(m.faces[0].vertices, vec![0, 1, 2, 3]);
    assert_eq!(rep(&m, 0), PolygonRepresentation::Face);
    // Catmull-Clark, and an open Line.
    let (mut e, id) = with_base(loose.clone());
    add(
        &mut e,
        id,
        "pmodel.createPolygons",
        json!({ "polygonType": 2 }),
    );
    assert_eq!(rep(&ok(&e, id), 0), PolygonRepresentation::CatmullClark);
    let (mut e, id) = with_base(loose);
    add(
        &mut e,
        id,
        "pmodel.createPolygons",
        json!({ "polygonType": 4 }),
    );
    assert_eq!(
        rep(&ok(&e, id), 0),
        PolygonRepresentation::Polyline {
            closed: false,
            curve: CurveKind::Line
        }
    );
}

#[test]
fn create_polygons_with_too_few_or_no_loose_points_makes_nothing() {
    let (mut e, id) = with_base(cube());
    add(&mut e, id, "pmodel.createPolygons", json!({}));
    assert_eq!(ok(&e, id), cube(), "every point is used");
    let two = Mesh {
        vertices: square()[..2].to_vec(),
        ..Default::default()
    };
    let (mut e, id) = with_base(two.clone());
    add(&mut e, id, "pmodel.createPolygons", json!({}));
    assert_eq!(ok(&e, id), two);
}

#[test]
fn create_polygons_fills_lines_or_curves() {
    let line = one_curve(&square(), true, CurveKind::Line);
    // Point Mode Line fills the closed line; the line stays.
    let (mut e, id) = with_base(line.clone());
    add(
        &mut e,
        id,
        "pmodel.createPolygons",
        json!({ "pointsOnly": 1 }),
    );
    let m = ok(&e, id);
    assert_eq!(m.faces.len(), 2);
    assert_eq!(rep(&m, 1), PolygonRepresentation::Face);
    assert_eq!(m.faces[1].material, "M", "takes the line's material");
    // Point Mode Curve skips a straight line.
    let (mut e, id) = with_base(line);
    add(
        &mut e,
        id,
        "pmodel.createPolygons",
        json!({ "pointsOnly": 2 }),
    );
    assert_eq!(ok(&e, id).faces.len(), 1);
    let curve = one_curve(&square(), false, smooth_curve());
    let (mut e, id) = with_base(curve);
    add(
        &mut e,
        id,
        "pmodel.createPolygons",
        json!({ "pointsOnly": 2, "polygonType": 1 }),
    );
    assert_eq!(rep(&ok(&e, id), 1), PolygonRepresentation::Subdivs);
}

#[test]
fn curve_to_bezier_puts_knots_on_the_points() {
    let pts = vec![DVec3::ZERO, DVec3::new(1., 0., 0.), DVec3::new(2., 0., 0.)];
    let (mut e, id) = with_base(one_curve(&pts, false, CurveKind::Line));
    add(&mut e, id, "curveToBezier", json!({ "length": 0.25 }));
    let m = ok(&e, id);
    assert_eq!(m.faces.len(), 1);
    assert_eq!(
        rep(&m, 0),
        PolygonRepresentation::Polyline {
            closed: false,
            curve: CurveKind::Bezier
        }
    );
    let got: Vec<DVec3> = m.faces[0]
        .vertices
        .iter()
        .map(|&v| m.vertices[v as usize])
        .collect();
    let x = |v: f64| DVec3::new(v, 0., 0.);
    // a0, out0, in1, a1, out1, in2, a2.
    assert_eq!(
        got,
        vec![x(0.), x(0.25), x(0.75), x(1.), x(1.25), x(1.75), x(2.)]
    );
    assert_eq!(m.faces[0].material, "M");
}

#[test]
fn curve_to_bezier_scales_each_side_and_picks_by_index() {
    let curve = one_curve(&square(), true, smooth_curve());
    let (mut e, id) = with_base(curve.clone());
    add(
        &mut e,
        id,
        "curveToBezier",
        json!({ "length": 1.0, "inTanScale": 0.5, "outTanScale": 0.0 }),
    );
    let m = ok(&e, id);
    let anchors = curves::bezier_anchors(
        &m.faces[0]
            .vertices
            .iter()
            .map(|&v| m.vertices[v as usize])
            .collect::<Vec<_>>(),
        true,
    );
    assert_eq!(anchors.len(), 4);
    for (a, p) in anchors.iter().zip(square()) {
        assert_eq!(a[1], p, "knots stay on the points");
        assert!(((a[0] - a[1]).length() - 0.5).abs() < 1e-12);
        assert_eq!(a[2], a[1], "a zero out scale folds the out handle");
    }
    // No curve number 1: nothing changes.
    let (mut e, id) = with_base(curve.clone());
    add(&mut e, id, "curveToBezier", json!({ "index": 1 }));
    assert_eq!(ok(&e, id), curve);
}
