//! Edges To Curves curve types (spec edges-to-curves-types v1.1,
//! E2C-01..34): measured point lists, Bezier handles, the command in
//! place and in a new mesh.
use glam::DVec3;
use operandi_core::edges_to_curves::{
    EdgeCurveType, EdgesToCurvesResult, bezier_points, chain_curve, edge_chains,
    edges_to_curves_geometry,
};
use operandi_core::*;

fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn close(a: &[DVec3], b: &[DVec3]) {
    assert_eq!(a.len(), b.len(), "{a:?} vs {b:?}");
    for (p, q) in a.iter().zip(b) {
        assert!((*p - *q).length() < 1e-12, "{a:?} vs {b:?}");
    }
}

/// The spec's open chain (5 points) and closed loop A B C D.
fn open_chain() -> Vec<DVec3> {
    vec![
        v(0., 0., 0.),
        v(1., 0., 0.),
        v(2., 0.5, 0.),
        v(3., 0.5, 0.5),
        v(4., 0., 1.),
    ]
}
fn loop_abcd() -> Vec<DVec3> {
    vec![v(0., 0., -1.), v(1., 0., -1.), v(1., 0., 0.), v(0., 0., 0.)]
}

#[test]
fn e2c_10_to_12_point_lists_for_open_chains_and_loops() {
    let w = 0.5;
    let open = open_chain();
    // E2C-10..12: open chains keep exactly their points.
    for kind in [
        EdgeCurveType::Polyline,
        EdgeCurveType::Spline,
        EdgeCurveType::BSpline,
    ] {
        let (pts, _, closed) = chain_curve(&open, false, kind, w);
        close(&pts, &open);
        assert!(!closed);
    }
    let [a, b, c, d] = loop_abcd().try_into().unwrap();
    // E2C-10: a closed Polyline draws A B C D A (stored closed).
    let (pts, kind, closed) = chain_curve(&loop_abcd(), true, EdgeCurveType::Polyline, w);
    close(&pts, &[a, b, c, d]);
    assert_eq!((kind, closed), (CurveKind::Line, true));
    // E2C-11: D A B C D A B, wrap points as the end controls.
    let (pts, kind, closed) = chain_curve(&loop_abcd(), true, EdgeCurveType::Spline, w);
    close(&pts, &[d, a, b, c, d, a, b]);
    assert_eq!(
        kind,
        CurveKind::Curve {
            start_control: true,
            end_control: true
        }
    );
    assert!(!closed);
    // E2C-12: A B C D A as B-Spline controls.
    let (pts, kind, closed) = chain_curve(&loop_abcd(), true, EdgeCurveType::BSpline, w);
    close(&pts, &[a, b, c, d, a]);
    assert_eq!((kind, closed), (CurveKind::BSpline, false));
}

#[test]
fn e2c_20_to_23_bezier_handles() {
    // Check numbers: a 2-point edge at w = 0.5.
    close(
        &bezier_points(&[v(1., 0., 0.), v(1., 0., -1.)], false, 0.5),
        &[
            v(1., 0., 0.),
            v(1., 0., -0.25),
            v(1., 0., -0.75),
            v(1., 0., -1.),
        ],
    );
    // Loop square: first handles (1.75,0,2.25) and, at the end, (2.25,0,1.75).
    let square = [v(2., 0., 2.), v(0., 0., 2.), v(0., 0., 0.), v(2., 0., 0.)];
    let pts = bezier_points(&square, true, 0.5);
    assert_eq!(pts.len(), 12, "4 spans, stored closed (13 with the repeat)");
    close(&pts[1..2], &[v(1.75, 0., 2.25)]);
    close(&pts[11..12], &[v(2.25, 0., 1.75)]);
    // E2C-20: an inner knot's handles are P ± (w/4)(next − prev).
    let open = open_chain();
    let pts = bezier_points(&open, false, 0.5);
    assert_eq!(pts.len(), 13);
    let d = (open[2] - open[0]) * 0.125;
    close(&[pts[2], pts[4]], &[open[1] - d, open[1] + d]);
    // E2C-23: w = 0 puts the handles on their knots; w = 1 doubles them.
    let flat = bezier_points(&open, false, 0.);
    for k in 0..open.len() - 1 {
        close(&flat[3 * k..3 * k + 3], &[open[k], open[k], open[k + 1]]);
    }
    let round = bezier_points(&open, false, 1.);
    close(&[round[4] - open[1]], &[(pts[4] - open[1]) * 2.]);
}

#[test]
fn e2c_15_a_branch_point_splits_the_runs() {
    // Edges 0-1, 1-2 and side edge 1-6: run 0-1-2 plus a 2-point run.
    let chains = edge_chains(&[(0, 1), (1, 2), (1, 6)]);
    assert_eq!(chains.len(), 2);
    assert_eq!(chains[0], (vec![0, 1, 2], false));
    let mut side = chains[1].0.clone();
    side.sort();
    assert_eq!(side, vec![1, 6]);
    // A loop comes back to its start.
    assert_eq!(
        edge_chains(&[(0, 1), (1, 2), (2, 3), (3, 0)]),
        vec![(vec![0, 1, 2, 3], true)]
    );
}

fn strip() -> Mesh {
    let face = |vertices: Vec<u32>| Face {
        vertices,
        uv: None,
        material: "Default".into(),
        smooth: false,
        part: None,
        material_label: None,
    };
    Mesh {
        vertices: vec![
            v(0., 0., 0.),
            v(1., 0., 0.),
            v(2., 0., 0.),
            v(0., 1., 0.),
            v(1., 1., 0.),
            v(2., 1., 0.),
        ],
        faces: vec![face(vec![0, 1, 4, 3]), face(vec![1, 2, 5, 4])].into(),
        ..Default::default()
    }
}

#[test]
fn e2c_14_16_17_geometry_keeps_faces_and_copies_points() {
    let m = strip();
    // E2C-16: one edge gives a 2-point curve of the type (a Bezier: 4).
    let EdgesToCurvesResult::InPlace(out, made) =
        edges_to_curves_geometry(&m, &[(0, 1)], EdgeCurveType::Bezier, false).unwrap()
    else {
        panic!("in place");
    };
    assert_eq!(out.faces.len(), 3, "E2C-17: faces kept");
    assert_eq!(
        out.faces[2].vertices,
        vec![6, 7, 8, 9],
        "E2C-14: new points"
    );
    assert_eq!(made.len(), 3);
    assert_eq!(
        out.attributes.representations[2],
        PolygonRepresentation::Polyline {
            closed: false,
            curve: CurveKind::Bezier
        }
    );
    // E2C-04: a new mesh holds only the curve.
    let EdgesToCurvesResult::NewMesh(only) =
        edges_to_curves_geometry(&m, &[(0, 1), (1, 2)], EdgeCurveType::BSpline, true).unwrap()
    else {
        panic!("new mesh");
    };
    assert_eq!(only.faces.len(), 1);
    assert_eq!(
        only.vertices,
        vec![m.vertices[0], m.vertices[1], m.vertices[2]]
    );
    // No edges, or an edge that isn't there, is refused.
    assert!(edges_to_curves_geometry(&m, &[], EdgeCurveType::Spline, false).is_err());
    assert!(edges_to_curves_geometry(&m, &[(0, 5)], EdgeCurveType::Spline, false).is_err());
}

#[test]
fn edges_to_curves_command_is_one_undo_step_in_place_or_new_mesh() {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = strip().into();
    e.synchronize_identities().unwrap();
    let source = e.scene.selection.item;
    e.scene.selection.mode = Mode::Edge;
    e.scene.selection.edges = vec![(0, 1), (1, 2)].into();
    let before = e.scene.clone();
    let run =
        |e: &mut Editor, kind, new_mesh| e.dispatch(Command::EdgesToCurves { kind, new_mesh });
    run(&mut e, EdgeCurveType::Spline, false).unwrap();
    assert_eq!(e.history.undo.last().unwrap().label, "Edges To Curves");
    assert_eq!(e.scene.active().unwrap().mesh.faces.len(), 3);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
    // E2C-04: Create New Mesh adds "Curve Mesh"; the source is unchanged.
    run(&mut e, EdgeCurveType::Bezier, true).unwrap();
    assert_eq!(e.scene.items.len(), 2);
    let new = e.scene.items.last().unwrap();
    assert_eq!(new.name, "Curve Mesh");
    assert_eq!(new.mesh.faces.len(), 1);
    assert_eq!(e.scene.selection.item, source);
    assert_eq!(
        e.scene.active().unwrap().mesh,
        before.active().unwrap().mesh
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
    // Outside Edge mode, or with nothing selected: refused, no change.
    e.scene.selection.mode = Mode::Polygon;
    assert!(run(&mut e, EdgeCurveType::Polyline, false).is_err());
    e.scene.selection.mode = Mode::Edge;
    e.scene.selection.edges.clear();
    assert!(run(&mut e, EdgeCurveType::Polyline, false).is_err());
    assert_eq!(e.scene.items.len(), 1);
}

#[test]
fn curve_type_names_and_order() {
    let names: Vec<_> = EdgeCurveType::ALL.iter().map(|t| t.script_name()).collect();
    assert_eq!(names, ["polyline", "spline", "bezier", "bspline"]);
    assert_eq!(
        EdgeCurveType::named("B-Spline Curve").unwrap(),
        EdgeCurveType::BSpline
    );
    assert_eq!(
        EdgeCurveType::named("BEZIER").unwrap(),
        EdgeCurveType::Bezier
    );
    assert!(EdgeCurveType::named("nurbs").is_err());
    assert_eq!(EdgeCurveType::from_index(3), Some(EdgeCurveType::BSpline));
}
