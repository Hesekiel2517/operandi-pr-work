//! Issue #28: editable falloff ramps through the native setters and evaluators.
use crate::mesh_stack_tools::{add, add_falloff, cube, ok, with_base};
use glam::DVec3;
use operandi_core::deformers::falloff_curve::FalloffCurve;
use operandi_core::*;
use serde_json::json;

const KEYS: &str = "keys:{[[0,1],[0.5,0.75],[1,0]]}";

fn command(e: &mut Editor, line: &str) -> Result<Option<String>> {
    command_line::run_line(e, line).expect("registered command")
}

fn ramp(start: DVec3, end: DVec3) -> Falloff {
    LinearFalloff {
        start,
        end,
        ..Default::default()
    }
    .into()
}

#[test]
fn default_curve_equals_linear_and_legacy_shapes_keep_their_encoding() {
    let shape = FalloffShape::Curve(FalloffCurve::default());
    for n in -1..=101 {
        let t = n as f64 / 100.;
        assert_eq!(shape.weight(t), FalloffShape::Linear.weight(t));
    }
    for (shape, saved) in [
        (FalloffShape::Linear, json!("Linear")),
        (FalloffShape::EaseIn, json!("EaseIn")),
        (FalloffShape::EaseOut, json!("EaseOut")),
        (FalloffShape::Smooth, json!("Smooth")),
        (
            FalloffShape::CUSTOM,
            json!({"Custom": {"ease_in": 0., "ease_out": 1.}}),
        ),
    ] {
        assert_eq!(serde_json::to_value(shape).unwrap(), saved);
        assert_eq!(
            serde_json::from_value::<FalloffShape>(saved).unwrap(),
            shape
        );
    }
}

#[test]
fn cubic_hits_keys_and_stays_monotone_between_them() {
    for keys in [
        [[0., 0.9], [0.125, 0.8], [0.75, 0.2], [1., 0.1]],
        [[0., 0.1], [0.125, 0.8], [0.75, 0.2], [1., 0.2]],
    ] {
        let curve = FalloffCurve::new(&keys).unwrap();
        for [t, w] in keys {
            assert_eq!(curve.weight(f64::from(t)), f64::from(w));
        }
        assert_eq!(curve.weight(-1.), f64::from(keys[0][1]));
        assert_eq!(curve.weight(2.), f64::from(keys[3][1]));
        for pair in keys.windows(2) {
            let [a, y0] = pair[0].map(f64::from);
            let [b, y1] = pair[1].map(f64::from);
            let mut previous = y0;
            for n in 1..=100 {
                let value = curve.weight(a + (b - a) * n as f64 / 100.);
                assert!((y0.min(y1)..=y0.max(y1)).contains(&value));
                assert!((value - previous) * (y1 - y0) >= 0.);
                previous = value;
            }
        }
    }
}

#[test]
fn curve_command_updates_a_live_move_and_undoes_and_redoes_with_it() {
    let (mut e, _) = with_base(cube());
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    let base = e.scene.active().unwrap().mesh.clone();
    e.dispatch(Command::SpatialFalloff(Some(ramp(-DVec3::X, DVec3::X))))
        .unwrap();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    e.dispatch(Command::Preview(Parameters {
        delta: DVec3::Y,
        ..Default::default()
    }))
    .unwrap();
    let linear = e.scene.active().unwrap().mesh.clone();

    command(&mut e, &format!("operandi.falloff.setCurve {KEYS}")).unwrap();
    let curved = e.scene.active().unwrap().mesh.clone();
    let shape = e.spatial_falloff.unwrap().shape().unwrap();
    for (&point, &moved) in base.vertices.iter().zip(&curved.vertices) {
        let expected = point + DVec3::Y * shape.weight((point.x + 1.) / 2.);
        assert!(expected.distance(moved) < 1e-9);
    }
    assert_ne!(curved, linear);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh, linear);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.active().unwrap().mesh, curved);
}

#[test]
fn invalid_keys_and_missing_shape_leave_tool_context_and_history_alone() {
    let mut e = Editor::default();
    assert!(command(&mut e, &format!("operandi.falloff.setCurve {KEYS}")).is_err());
    e.dispatch(Command::SpatialFalloff(Some(ramp(DVec3::ZERO, DVec3::X))))
        .unwrap();
    let before = e.spatial_falloff;
    let history = e.history.undo.len();
    assert!(
        command_exec::run(&mut e, "operandi.falloff.setCurve", &serde_json::Map::new(),).is_err()
    );
    for keys in ["[[0,1],[0,0],[1,0]]", "[[0.2,1],[1,0]]", "[[0,1],[1,-0.1]]"] {
        assert!(
            command(
                &mut e,
                &format!("operandi.falloff.setCurve keys:{{{keys}}}")
            )
            .is_err()
        );
    }
    assert_eq!(e.spatial_falloff, before);
    assert_eq!(e.history.undo.len(), history);
}

#[test]
fn curve_tool_layer_reopens_with_the_same_keys() {
    let mut e = Editor::default();
    e.dispatch(Command::SpatialFalloff(Some(ramp(DVec3::ZERO, DVec3::X))))
        .unwrap();
    let added = vec![(ramp(DVec3::ZERO, DVec3::Y), MixMode::Multiply)];
    e.dispatch(Command::AddedFalloffs(added)).unwrap();
    command(&mut e, &format!("operandi.falloff.setCurve layer:1 {KEYS}")).unwrap();
    let keys = command(&mut e, "operandi.falloff.getCurve layer:1")
        .unwrap()
        .unwrap();
    let data = persistence::encode(&e.scene).unwrap();
    let mut reopened = Editor {
        scene: persistence::decode(&data).unwrap(),
        ..Default::default()
    };
    reopened.restore_tool_curves();
    assert_eq!(
        command(&mut reopened, "operandi.falloff.getCurve layer:1").unwrap(),
        Some(keys)
    );
    assert_eq!(reopened.spatial_falloff, e.spatial_falloff);
    assert_eq!(reopened.added_falloffs, e.added_falloffs);
}

#[test]
fn curve_mesh_stack_item_evaluates_in_its_op_and_survives_reopen() {
    let base = cube();
    let (mut e, id) = with_base(base.clone());
    let op = add(
        &mut e,
        id,
        "xfrm.push.item",
        json!({"dist": 0.1 * 3f64.sqrt()}),
    );
    let falloff = add_falloff(&mut e, op, ramp(-DVec3::Y, DVec3::Y));
    let prior = ok(&e, id);
    let args = json!({"falloff": falloff, "keys": [[0.,1.],[0.25,0.9],[0.75,0.6],[1.,0.]]});
    command_exec::run(
        &mut e,
        "operandi.falloff.setCurve",
        args.as_object().unwrap(),
    )
    .unwrap();
    let curved = ok(&e, id);
    for (&point, &moved) in base.vertices.iter().zip(&curved.vertices) {
        let weight = if point.y > 0. { 0.6_f32 } else { 0.9_f32 };
        assert!(moved.distance(point * (1. + 0.2 * f64::from(weight))) < 1e-9);
    }
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(ok(&e, id), prior);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(ok(&e, id), curved);
    let reopened = Editor {
        scene: persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap(),
        ..Default::default()
    };
    assert_eq!(ok(&reopened, id), curved);
}
