//! The Expression Multi rig node: up to four formulas over the same
//! inputs, each output driving its own channels, unwired inputs with a
//! value of their own, errors that stay with the formula they're in.
use operandi_core::*;
use serde_json::Value;

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("headless")
}

fn ok(e: &mut Editor, text: &str) -> Option<String> {
    line(e, text).unwrap_or_else(|err| panic!("{text}: {err}"))
}

fn item(e: &mut Editor) -> u64 {
    e.scene.new_mesh().unwrap();
    e.scene.items.last().unwrap().id
}

/// Adds an unwired Expression Multi with these formula arguments.
fn node(e: &mut Editor, formulas: &str) -> u64 {
    ok(
        e,
        &format!("operandi.rig.modifierAdd kind:expressionMulti item:0 {formulas}"),
    );
    e.scene.animation.rig.pieces.last().unwrap().id
}

fn connect(e: &mut Editor, from: &str, to: &str) {
    ok(e, &format!("operandi.graph.connect from:{from} to:{to}"));
}

fn shown(e: &Editor, item: u64, name: &str) -> f64 {
    let s = e.evaluated(evaluate::Purpose::Final);
    animation::read(&s, &animation::ChannelKey::new(item, name)).unwrap()
}

/// `turn` on a control item sends a target round a circle of radius 2.
fn circle() -> (Editor, u64, u64, u64) {
    let mut e = Editor::default();
    let (control, target) = (item(&mut e), item(&mut e));
    ok(
        &mut e,
        &format!("operandi.rig.userChannelAdd item:{control} name:turn type:float"),
    );
    let n = node(&mut e, "exprX:{r * cos(turn)} exprY:{r * sin(turn)}");
    connect(
        &mut e,
        &format!("item:{control}.turn"),
        &format!("piece:{n}.turn"),
    );
    ok(
        &mut e,
        &format!("operandi.graph.set port:piece:{n}.r value:2"),
    );
    for (out, axis) in [("outX", "X"), ("outY", "Y")] {
        connect(
            &mut e,
            &format!("piece:{n}.{out}"),
            &format!("item:{target}.pos.{axis}"),
        );
    }
    (e, control, target, n)
}

fn turn(e: &mut Editor, control: u64, value: f64) {
    ok(
        e,
        &format!("operandi.graph.set port:item:{control}.turn value:{value}"),
    );
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} isn't {b}");
}

#[test]
fn each_output_drives_its_own_channels_from_shared_inputs() {
    let (mut e, control, target, n) = circle();
    near(shown(&e, target, "pos.X"), 2.);
    near(shown(&e, target, "pos.Y"), 0.);
    turn(&mut e, control, std::f64::consts::FRAC_PI_2);
    near(shown(&e, target, "pos.X"), 0.);
    near(shown(&e, target, "pos.Y"), 2.);
    // One output into a second channel: the first wire stays.
    connect(
        &mut e,
        &format!("piece:{n}.outY"),
        &format!("item:{target}.scl.Z"),
    );
    near(shown(&e, target, "scl.Z"), 2.);
    near(shown(&e, target, "pos.Y"), 2.);
    // The document's own values are untouched.
    let at = e.scene.item(target).unwrap().transform.translation;
    assert_eq!(at, glam::DVec3::ZERO);
}

#[test]
fn an_unwired_input_holds_a_value_that_can_be_keyed() {
    let (mut e, _, target, n) = circle();
    let r = animation::ChannelKey::new(n, "in.r");
    assert_eq!(animation::read(&e.scene, &r), Some(2.));
    assert!(animation::keyable_channels(&e.scene, n).contains(&"in.r".into()));
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(animation::read(&e.scene, &r), Some(0.), "0 until it's set");
    for _ in 0..3 {
        e.dispatch(Command::Redo).unwrap();
    }
    near(shown(&e, target, "pos.X"), 2.);
    let refused = line(
        &mut e,
        &format!("operandi.graph.set port:piece:{n}.turn value:1"),
    );
    assert!(
        refused
            .unwrap_err()
            .contains("takes its value from its wire")
    );
}

#[test]
fn a_formula_that_cannot_be_read_is_refused_and_changes_nothing() {
    let (mut e, _, _, n) = circle();
    let before = e.scene.animation.rig.clone();
    for (args, why) in [
        ("exprX:{1} exprZ:{sin(}", "Expression error in exprZ at 5"),
        (
            "expr:{1}",
            "Expression Multi takes exprX, exprY, exprZ, exprW",
        ),
        ("output:1:pos.X", "Expression Multi has 4 outputs"),
    ] {
        let refused = line(
            &mut e,
            &format!("operandi.rig.modifierSet piece:{n} {args}"),
        );
        let refused = refused.unwrap_err();
        assert!(refused.contains(why), "{refused}");
        assert!(e.scene.animation.rig == before, "{args}");
    }
    let refused = line(
        &mut e,
        "operandi.rig.modifierAdd kind:expression item:0 exprX:{1}",
    );
    assert!(refused.unwrap_err().contains("is for Expression Multi"));
}

#[test]
fn an_output_without_an_answer_leaves_its_channel_and_the_others_carry_on() {
    let (mut e, _, target, n) = circle();
    e.scene.item_mut(target).unwrap().transform.translation.y = 7.;
    ok(
        &mut e,
        &format!("operandi.graph.setting node:piece:{n} name:exprY value:{{1 / zero}}"),
    );
    near(shown(&e, target, "pos.X"), 2.);
    near(shown(&e, target, "pos.Y"), 7.);
    // Cleared, it gives nothing either.
    ok(
        &mut e,
        &format!("operandi.rig.modifierSet piece:{n} exprY:{{}}"),
    );
    near(shown(&e, target, "pos.Y"), 7.);
    // Off, the whole node leaves its channels alone.
    ok(
        &mut e,
        &format!("operandi.rig.set piece:{n} channel:enable value:0"),
    );
    near(shown(&e, target, "pos.X"), 0.);
}

#[test]
fn outputs_feed_other_nodes_and_loops_are_refused() {
    let (mut e, _, target, n) = circle();
    ok(&mut e, "operandi.rig.modifierAdd kind:math item:0");
    let math = e.scene.animation.rig.pieces.last().unwrap().id;
    connect(
        &mut e,
        &format!("piece:{n}.outX"),
        &format!("piece:{math}.A"),
    );
    ok(
        &mut e,
        &format!("operandi.graph.set port:piece:{math}.B value:10"),
    );
    connect(
        &mut e,
        &format!("piece:{math}.out"),
        &format!("item:{target}.pos.Z"),
    );
    near(shown(&e, target, "pos.Z"), 12.);
    let refused = line(
        &mut e,
        &format!("operandi.graph.connect from:piece:{math}.out to:piece:{n}.r"),
    );
    assert!(refused.unwrap_err().contains("depend on itself"));
    // Only the outputs it has.
    let refused = line(
        &mut e,
        &format!("operandi.graph.connect from:piece:{n}.out to:piece:{math}.B"),
    );
    assert!(refused.is_err());
}

#[test]
fn deleting_the_node_takes_its_wires_and_undo_brings_them_back() {
    let (mut e, _, target, n) = circle();
    ok(
        &mut e,
        &format!("operandi.graph.disconnect to:item:{target}.pos.Y"),
    );
    near(shown(&e, target, "pos.X"), 2.);
    e.dispatch(Command::Undo).unwrap();
    ok(&mut e, &format!("operandi.rig.remove piece:{n}"));
    assert!(e.scene.animation.rig.pieces.is_empty(), "no loose links");
    near(shown(&e, target, "pos.X"), 0.);
    e.dispatch(Command::Undo).unwrap();
    near(shown(&e, target, "pos.X"), 2.);
}

#[test]
fn the_schematic_shows_four_outputs_the_inputs_and_live_values() {
    let (e, _, target, n) = circle();
    let model = rig_schematic::build(&e.scene);
    let key = format!("piece:{n}");
    let shown = model.nodes.iter().find(|x| x.key == key).unwrap();
    assert_eq!(shown.outputs, ["outX", "outY", "outZ", "outW"]);
    assert_eq!(shown.inputs, ["r", "turn"]);
    assert_eq!(
        shown.detail.as_deref(),
        Some("outX = r * cos(turn); outY = r * sin(turn)")
    );
    let wire = model.wires.iter().find(|w| w.to_port == "pos.X").unwrap();
    assert_eq!((&wire.from, wire.from_port.as_str()), (&key, "outX"));
    assert_eq!(wire.to, format!("item:{target}"));
    let posed = e.evaluated(evaluate::Purpose::Final);
    let value =
        |port| rigging::schematic_values::port_value(&posed, &model.wires, &key, port, true);
    assert_eq!(value("outX"), Some(2.));
    assert_eq!(value("outZ"), None, "no formula, no value");
}

#[test]
fn it_saves_as_its_own_version_and_comes_back_whole() {
    let (e, _, target, n) = circle();
    let version = scene_features::version_of("expression_multi").expect("a feature");
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(doc["version"].as_u64().unwrap() >= u64::from(version));
    let back = persistence::decode(&bytes).unwrap();
    assert!(back.animation.rig == e.scene.animation.rig);
    assert!(back.animation.rig.piece(n).is_some());
    let reopened = Editor {
        scene: back,
        ..Default::default()
    };
    near(shown(&reopened, target, "pos.X"), 2.);
    doc["version"] = (version - 1).into();
    let older = serde_json::to_vec(&doc).unwrap();
    assert!(persistence::decode(&older).is_err());
}
