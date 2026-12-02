//! Python Mesh Op (`python.meshop.item`) without Python: core never has
//! an interpreter (operandi-python installs one), so here the op loads,
//! saves, checks its values and its channel header, keeps its trust gate,
//! and fails with "Python isn't in this build" while passing its input
//! through. Running scripts is tested in operandi-python (meshop_tests.rs)
//! and through the bridge (operandi-mcp tests/pymeshop.rs).
use crate::mesh_stack_tools::{add, cube, with_base};
use operandi_core::mesh_stack::OpStatus;
use operandi_core::meshop_python::{self as py, Channel, ChannelKind, PYTHON_MESHOP, PyOpValues};
use operandi_core::{Command, Editor, persistence};
use serde_json::json;

const CODE: &str = "# python
# channels:
#   size: distance = 0.5  \"Size\"
#   count: integer = 3
#   flip: bool = True
#   name: string = \"Scales\"  \"Material\"
#   tint: rgb = (1.0, 0.5, 0.25)
#   angle: angle
def run(mesh, channels):
    return mesh
";

#[test]
fn the_channel_header_declares_typed_channels_with_labels() {
    let (channels, issues) = py::declared_channels(CODE);
    assert!(issues.is_empty(), "{issues:?}");
    let got: Vec<(&str, ChannelKind, serde_json::Value, &str)> = channels
        .iter()
        .map(|c| (c.name.as_str(), c.kind, c.value.clone(), c.label.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            ("size", ChannelKind::Distance, json!(0.5), "Size"),
            ("count", ChannelKind::Integer, json!(3), ""),
            ("flip", ChannelKind::Boolean, json!(true), ""),
            ("name", ChannelKind::String, json!("Scales"), "Material"),
            ("tint", ChannelKind::Rgb, json!([1.0, 0.5, 0.25]), ""),
            ("angle", ChannelKind::Angle, json!(0.0), ""),
        ]
    );
    // Lines that don't read are warnings with their line; the block ends
    // at the first line that isn't an indented comment.
    let (channels, issues) = py::declared_channels(
        "# channels:\n#   size: bogus = 1\n#   2bad: float = 1\n#   ok: float = 2\nx = 1\n#   late: float\n",
    );
    assert_eq!(channels.len(), 1);
    assert_eq!(channels[0].name, "ok");
    assert_eq!(issues.len(), 2);
    assert_eq!(issues[0].line, Some(2));
    assert!(issues[0].message.contains("isn't a channel type"));
    assert!(!issues[0].is_error());
}

#[test]
fn adding_declared_channels_keeps_values_and_replaces_changed_types() {
    let mut v = PyOpValues::default();
    v.channels
        .push(Channel::new("size", ChannelKind::Distance, json!(2.0)).unwrap());
    v.channels
        .push(Channel::new("count", ChannelKind::String, json!("x")).unwrap());
    let changed = py::add_declared(&mut v, CODE);
    // size keeps its value (and gains the label); count's type changed.
    assert_eq!(v.channel("size").unwrap().value, json!(2.0));
    assert_eq!(v.channel("size").unwrap().label, "Size");
    assert_eq!(v.channel("count").unwrap().value, json!(3));
    assert_eq!(changed, ["count", "flip", "name", "tint", "angle"]);
}

#[test]
fn values_are_checked_when_they_load() {
    let good = json!({"code": "", "channels": [{"name": "n", "type": "integer", "value": 2.0}], "trust": ""});
    // 2.0 reads as the whole number 2.
    assert_eq!(PyOpValues::read(&good).unwrap().channels[0].value, json!(2));
    for (bad, says) in [
        (
            json!({"channels": [{"name": "a b", "type": "float", "value": 1}]}),
            "isn't a channel name",
        ),
        (
            json!({"channels": [{"name": "a", "type": "float", "value": 1}, {"name": "a", "type": "float", "value": 2}]}),
            "Two channels",
        ),
        (
            json!({"channels": [{"name": "a", "type": "integer", "value": 1.5}]}),
            "whole number",
        ),
        (
            json!({"channels": [{"name": "a", "type": "xyz", "value": "up"}]}),
            "three numbers",
        ),
        (
            json!({"channels": [{"name": "a", "type": "spline", "value": 1}]}),
            "unknown variant",
        ),
        (json!({"code": "", "extra": 1}), "unknown field"),
    ] {
        let e = PyOpValues::read(&bad).unwrap_err();
        assert!(e.contains(says), "{bad}: {e}");
    }
}

#[test]
fn approval_belongs_to_the_code() {
    let mut v = PyOpValues {
        code: "def run(mesh, channels):\n    pass\n".into(),
        ..Default::default()
    };
    assert!(!v.approved());
    v.trust = py::trust_token(&v.code);
    assert!(v.approved());
    // Windows line ends are the same code.
    assert_eq!(py::trust_token(&v.code.replace('\n', "\r\n")), v.trust);
    // Any change to the code withdraws the approval.
    v.code.push_str("# more\n");
    assert!(!v.approved());
    // A token someone else's installation made doesn't fit here.
    v.trust = "0123456789abcdef0123456789abcdef".into();
    assert!(!v.approved());
}

/// A cube with a Python Mesh Op holding `values`.
fn cube_with(values: serde_json::Value) -> (Editor, u64) {
    let (mut e, id) = with_base(cube());
    add(&mut e, id, PYTHON_MESHOP, values);
    (e, id)
}

fn status(e: &Editor, id: u64) -> (OpStatus, usize) {
    let r = e
        .mesh_stack
        .current(&e.scene, e.scene.item(id).unwrap())
        .unwrap();
    (r.statuses[0].clone(), r.mesh.vertices.len())
}

#[test]
fn without_python_the_op_fails_and_passes_its_input_through() {
    let code = "def run(mesh, channels):\n    return Mesh()\n";
    let (e, id) = cube_with(json!({"code": code, "trust": py::trust_token(code)}));
    assert!(py::engine().is_none(), "core tests run without an engine");
    let (s, points) = status(&e, id);
    assert_eq!(s, OpStatus::Failed(py::NO_PYTHON.into()));
    assert_eq!(points, 8);
    // Not approved comes first: it is the person's next step anywhere.
    let (e, id) = cube_with(json!({"code": code}));
    assert_eq!(status(&e, id).0, OpStatus::Failed(py::NOT_APPROVED.into()));
    // No script yet: the mesh passes through, with a hint.
    let (e, id) = cube_with(json!({}));
    let (s, points) = status(&e, id);
    assert!(
        matches!(&s, OpStatus::Noted(n) if n[0].text.starts_with("No script yet")),
        "{s:?}"
    );
    assert_eq!(points, 8);
    // The engine's check needs Python too.
    assert_eq!(py::check(code).unwrap_err(), py::NO_PYTHON);
    // Approved, it runs (Python scripting is always on); without an
    // engine it says Python isn't in this build.
    let (e, id) = cube_with(json!({"code": code, "trust": py::trust_token(code)}));
    assert_eq!(status(&e, id).0, OpStatus::Failed(py::NO_PYTHON.into()));
}

#[test]
fn code_channels_and_approval_save_reopen_undo_and_redo() {
    let code = CODE.to_string();
    let mut v = PyOpValues {
        code: code.clone(),
        trust: py::trust_token(&code),
        ..Default::default()
    };
    py::add_declared(&mut v, &code);
    let (mut e, id) = cube_with(json!({}));
    let op = operandi_core::mesh_stack_editor::OpRef {
        item: id,
        op: e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap().ops[0].id,
    };
    let serde_json::Value::Object(values) = v.to_value() else {
        unreachable!()
    };
    let undo = e.history.undo.len();
    e.dispatch(Command::MeshOpSet { op, values }).unwrap();
    assert_eq!(e.history.undo.len(), undo + 1, "one undo step");
    let read = |e: &Editor| {
        PyOpValues::read(
            &e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap().ops[0]
                .kind
                .values(),
        )
        .unwrap()
    };
    assert_eq!(read(&e), v);
    let reopened = Editor {
        scene: persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap(),
        ..Default::default()
    };
    let back = read(&reopened);
    assert_eq!(back, v);
    assert!(
        back.approved(),
        "approved here, so approved when reopened here"
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(read(&e), PyOpValues::default());
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(read(&e), v);
}

#[test]
fn the_op_is_in_the_python_folder_and_reads_time_only_when_the_script_does() {
    let def = operandi_core::meshop_types::op_def(PYTHON_MESHOP).unwrap();
    assert_eq!((def.label(), def.folder()), ("Python Mesh Op", "Python"));
    assert!(def.takes_selection() && def.runs_without_polygons() && def.takes_falloffs());
    assert!(!def.uses_time_with(&json!({"code": "def run(mesh, channels):\n    pass\n"})));
    assert!(def.uses_time_with(&json!({"code": "def run(m, c):\n    t = scene_time\n"})));
}

#[test]
fn polygon_kind_names_go_both_ways() {
    use operandi_core::meshop_python_data::{kind_from_name, kind_name};
    for name in [
        "face",
        "subdiv",
        "catmull_clark",
        "patch",
        "line",
        "closed_line",
        "curve",
        "closed_curve",
        "bspline",
        "closed_bspline",
        "bezier",
        "closed_bezier",
    ] {
        let kind = kind_from_name(name).unwrap();
        assert_eq!(kind_name(&kind), name);
    }
    assert!(kind_from_name("closed_face").is_none());
    assert!(kind_from_name("blob").is_none());
}

#[test]
fn every_preset_declares_its_channels_cleanly() {
    let presets = py::presets();
    assert!(presets.len() >= 4);
    for p in &presets {
        let (channels, issues) = py::declared_channels(p.code);
        assert!(issues.is_empty(), "{}: {issues:?}", p.name);
        assert!(!channels.is_empty(), "{}", p.name);
        assert!(p.code.contains("def run(mesh, channels):"), "{}", p.name);
        assert_eq!(py::preset(&p.name.to_lowercase()).unwrap().name, p.name);
    }
}
