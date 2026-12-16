//! The path ops' and Radial Sweep's missing settings (clone-family
//! settings list, research efb9744): Curve Clone and Pen Clone get the
//! clone effector's rows, Curve Index and Align to Normal save under the
//! reference's names (`index`, `orient`), and the rows Operandi doesn't
//! use yet are saved only (MFP-Q9d..f).
use crate::mesh_stack_tools::{add, cube, with_base};
use operandi_core::curve_ops::{CurveCloneOp, PathOp};
use operandi_core::mesh_stack::OpStatus;
use operandi_core::meshop_types::op_def;
use operandi_core::*;
use serde_json::json;

/// The stack's result and whether every op ran cleanly.
fn run(id: &str, values: serde_json::Value) -> (Mesh, bool) {
    let (mut e, item) = with_base(cube());
    add(&mut e, item, id, values);
    let r = e
        .mesh_stack
        .current(&e.scene, e.scene.item(item).unwrap())
        .unwrap();
    let clean = r.statuses.iter().all(|s| *s == OpStatus::Ok);
    ((*r.mesh).clone(), clean)
}
/// Pen Clone with points at (3, 0, 0) and (6, 0, 0): one copy at the
/// second (the source counts as the first, CC-Q3), not turned.
fn pen(extra: serde_json::Value) -> Mesh {
    let mut values = json!({ "points": [[3.0, 0.0, 0.0], [6.0, 0.0, 0.0]], "align": false,
        "orient": false });
    values
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    let (m, clean) = run("pen.clone.item", values);
    assert!(clean);
    m
}
fn lowest_y(m: &Mesh, from: usize) -> f64 {
    m.vertices[from..]
        .iter()
        .map(|p| p.y)
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn path_ops_save_the_reference_names_and_defaults() {
    for id in ["curve.clone.item", "pen.clone.item", "curve.extrude.item"] {
        let d = op_def(id).unwrap().defaults();
        assert_eq!(d["index"], json!(0), "{id}");
        assert_eq!(d["orient"], json!(true), "{id}");
        assert!(d.get("curveIndex").is_none() && d.get("alignNormal").is_none());
        assert_eq!(d["tolerance"], json!(0.001), "{id}");
        for key in ["offsetx", "offsety", "reversex", "reversey"] {
            assert!(d.get(key).is_some(), "{id} has {key}");
        }
    }
    for id in ["curve.clone.item", "pen.clone.item"] {
        let d = op_def(id).unwrap().defaults();
        assert_eq!(d["vertexOnly"], json!(false), "{id}");
        assert_eq!(d["scalePivot"], json!(2), "{id}: Bottom");
        assert_eq!(d["sourceIndex"], json!("..."), "{id}");
    }
    assert_eq!(
        op_def("pen.clone.item").unwrap().defaults()["corner"],
        json!(true)
    );
    let extrude = op_def("curve.extrude.item").unwrap().defaults();
    assert_eq!(
        (&extrude["uvs"], &extrude["angle"]),
        (&json!(1), &json!(0.0))
    );
}

/// Scenes saved before: `curveIndex` and `alignNormal` still read, and
/// Scale Pivot reads Bottom, which is how path copies were always held.
#[test]
fn old_path_op_values_read_as_before() {
    let mut saved = serde_json::to_value(CurveCloneOp::default().0).unwrap();
    let o = saved.as_object_mut().unwrap();
    for key in [
        "index",
        "orient",
        "vertexOnly",
        "scalePivot",
        "source",
        "sourceIndex",
        "tolerance",
        "offsetx",
        "offsety",
        "reversex",
        "reversey",
        "corner",
        "uvs",
        "angle",
    ] {
        assert!(o.remove(key).is_some(), "{key} is saved");
    }
    o.insert("curveIndex".into(), json!(2));
    o.insert("alignNormal".into(), json!(true));
    let back: PathOp = serde_json::from_value(saved).unwrap();
    assert_eq!((back.curve_index, back.align_normal), (2, true));
    assert_eq!(back.scale_pivot, 2);
    assert!(!back.vertex_only && back.corner && back.uvs == 1);
}

#[test]
fn pen_clone_scale_pivot_picks_the_point_held_on_the_path() {
    // Bottom: the copy stands on the path point; Center: it is centred.
    assert!(lowest_y(&pen(json!({})), 8).abs() < 1e-9);
    assert!((lowest_y(&pen(json!({ "scalePivot": 0 })), 8) + 0.5).abs() < 1e-9);
    assert!((lowest_y(&pen(json!({ "scalePivot": 1 })), 8) + 1.0).abs() < 1e-9);
}

#[test]
fn pen_clone_vertex_only_keeps_the_copied_points_only() {
    let full = pen(json!({}));
    let points = pen(json!({ "vertexOnly": true }));
    assert_eq!(
        full.faces.len(),
        12,
        "one copy: the source counts as the first"
    );
    assert_eq!(points.faces.len(), 6, "the source's polygons only");
    assert_eq!(points.vertices.len(), full.vertices.len());
}

#[test]
fn saved_only_rows_change_nothing() {
    let before = pen(json!({}));
    let after = pen(json!({ "tolerance": 0.5, "offsetx": 1.0, "reversey": true, "corner": false }));
    assert_eq!(before.vertices, after.vertices);
    let (plain, _) = run("radial.sweep.item", json!({}));
    let (rows, clean) = run(
        "radial.sweep.item",
        json!({ "tolerance": 0.2, "offsetx": 1.0, "offsety": 2.0, "reversex": true,
                "reversey": true, "angle": 0.5 }),
    );
    assert!(clean);
    assert_eq!(plain.vertices, rows.vertices);
}

#[test]
fn bad_rows_are_refused() {
    let at = json!([[3.0, 0.0, 0.0], [6.0, 0.0, 0.0]]);
    assert!(!run("pen.clone.item", json!({ "points": at, "scalePivot": 9 })).1);
    assert!(!run("curve.extrude.item", json!({ "points": at, "uvs": 3 })).1);
}
