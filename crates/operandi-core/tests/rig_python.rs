//! Python Expression (rig_python.rs) without an interpreter: adding and
//! editing one, the approval token, its input ports in the Schematic,
//! undo and save/reopen, and what it does where Python isn't installed.
//! Running scripts is tested in operandi-python (expression_tests.rs).
use operandi_core::*;
use serde_json::json;

fn item(e: &mut Editor) -> u64 {
    e.scene.new_mesh().unwrap();
    e.scene.items.last().unwrap().id
}

fn run(e: &mut Editor, name: &str, args: serde_json::Value) -> Result<()> {
    command_exec::run(e, name, args.as_object().unwrap())
}

fn piece(e: &Editor) -> rig::Piece {
    e.scene.animation.rig.pieces.last().unwrap().clone()
}

const CODE: &str =
    "# inputs: drive, gain\n\ndef run(inputs):\n    return inputs['drive'] * inputs['gain']\n";

#[test]
fn adding_one_is_a_known_modifier_with_one_undo_step() {
    let mut e = Editor::default();
    let a = item(&mut e);
    let b = item(&mut e);
    run(
        &mut e,
        "operandi.rig.pythonAdd",
        json!({"output": format!("{b}:rot.Z"), "inputs": format!("drive={a}:pos.X")}),
    )
    .unwrap();
    let p = piece(&e);
    assert_eq!(p.kind, rig_python::KIND);
    assert!(!p.is_missing());
    assert_eq!(rig::label(&p.kind), "Python Expression");
    assert_eq!(rig_python::code(&p), rig_python::DEFAULT_CODE);
    assert_eq!(p.item, b);
    assert_eq!(p.names["driven"], "rot.Z");
    assert_eq!(p.names["in.drive"], format!("{a}:pos.X"));
    // Not approved until someone approves it here.
    assert!(!rig_python::approved(&p));
    assert_eq!(rig::channel_names(&p), ["enable"]);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.animation.rig.pieces.is_empty());
}

#[test]
fn new_code_without_a_token_is_no_longer_approved() {
    let mut e = Editor::default();
    let b = item(&mut e);
    let token = meshop_python::trust_token(CODE);
    run(
        &mut e,
        "operandi.rig.pythonAdd",
        json!({"output": format!("{b}:pos.Y"), "code": CODE, "trust": token}),
    )
    .unwrap();
    let id = piece(&e).id;
    assert!(rig_python::approved(&piece(&e)));
    // A token made for other code doesn't approve this one.
    run(
        &mut e,
        "operandi.rig.pythonSet",
        json!({"piece": id, "code": "def run(inputs):\n    return 1\n"}),
    )
    .unwrap();
    assert!(!rig_python::approved(&piece(&e)));
    run(
        &mut e,
        "operandi.rig.pythonSet",
        json!({"piece": id, "code": CODE, "trust": "0123"}),
    )
    .unwrap();
    assert!(!rig_python::approved(&piece(&e)));
    // Not a Python Expression: refused.
    run(
        &mut e,
        "operandi.rig.modifierAdd",
        json!({"kind": "math", "item": b}),
    )
    .unwrap();
    let math = piece(&e).id;
    let err = run(
        &mut e,
        "operandi.rig.pythonSet",
        json!({"piece": math, "code": CODE}),
    )
    .unwrap_err();
    assert!(err.contains("isn't a Python Expression"), "{err}");
}

#[test]
fn declared_inputs_are_ports_and_wires_survive_reopening() {
    let mut e = Editor::default();
    let a = item(&mut e);
    let b = item(&mut e);
    let token = meshop_python::trust_token(CODE);
    run(
        &mut e,
        "operandi.rig.pythonAdd",
        json!({"output": format!("{b}:pos.Y"), "inputs": format!("drive={a}:pos.X"), "code": CODE, "trust": token}),
    )
    .unwrap();
    let id = piece(&e).id;
    let s = rig_schematic::build(&e.scene);
    let node = s
        .nodes
        .iter()
        .find(|n| n.key == format!("piece:{id}"))
        .unwrap();
    assert_eq!(node.inputs, ["drive", "gain"]);
    assert_eq!(node.outputs, ["out"]);
    assert_eq!(s.wires.len(), 2, "drive in, out to b");
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back.animation.rig, e.scene.animation.rig);
    assert!(rig_python::approved(back.animation.rig.piece(id).unwrap()));
    // A loop is refused like any modifier's.
    let err = run(
        &mut e,
        "operandi.rig.pythonSet",
        json!({"piece": id, "inputs": format!("gain={b}:pos.Y")}),
    )
    .unwrap_err();
    assert!(err.contains("depend on itself"), "{err}");
}

#[test]
fn headers_declare_inputs_and_warn_about_bad_names() {
    let (names, issues) = rig_python::declared_inputs("# inputs: a, b_2, 3x\n# INPUTS: a, c\n");
    assert_eq!(names, ["a", "b_2", "c"]);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].line, Some(1));
    // A Python Mesh Op channel called inputs still declares a channel.
    let (channels, _) =
        meshop_python::declared_channels("# channels:\n#   inputs: float = 1\n#   b: float = 2\n");
    assert_eq!(channels.len(), 2);
}
