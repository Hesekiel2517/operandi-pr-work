//! Panel presets (channel_presets.rs): values saved from one item's
//! channels load onto another item of the same names, as one undo step;
//! channels the preset doesn't hold, and ones the target lacks, are left.
use glam::DVec3;
use operandi_core::animation::{self, ChannelKey};
use operandi_core::preset::channel_presets::{self, ChannelPresets, Preset};
use operandi_core::*;

fn two_items() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let a = e.scene.active().unwrap().id;
    e.scene.item_mut(a).unwrap().transform.translation = DVec3::new(1., 2., 3.);
    e.scene.item_mut(a).unwrap().transform.rotation = DVec3::new(0., 30., 0.);
    e.dispatch(Command::NewMesh).unwrap();
    let b = e.scene.active().unwrap().id;
    (e, a, b)
}
fn read(e: &Editor, item: u64, name: &str) -> f64 {
    animation::read(&e.scene, &ChannelKey::new(item, name)).unwrap()
}
fn keys(item: u64, names: &[&str]) -> Vec<ChannelKey> {
    names.iter().map(|n| ChannelKey::new(item, n)).collect()
}
fn apply(e: &mut Editor, preset: &Preset, keys: Vec<ChannelKey>) -> Result<()> {
    let edit = channel_presets::resolve(&e.scene, preset, keys);
    command_line::run_line(e, &edit.line()).unwrap().map(|_| ())
}

#[test]
fn a_saved_preset_loads_onto_another_item_as_one_undo_step() {
    let (mut e, a, b) = two_items();
    let shown: Vec<(String, ChannelKey)> = keys(a, &["pos.X", "pos.Y", "rot.Y"])
        .into_iter()
        .map(|k| ("Mesh".to_owned(), k))
        .collect();
    let values = channel_presets::capture(&e.scene, &shown);
    assert_eq!(values.len(), 3);
    let mut store = ChannelPresets::default();
    store.add("Mesh", "Moved", true, values).unwrap();
    let preset = store.of("Mesh")[0].clone();

    let undo = e.history.undo.len();
    apply(
        &mut e,
        &preset,
        keys(b, &["pos.X", "pos.Y", "pos.Z", "rot.Y"]),
    )
    .unwrap();
    assert_eq!(read(&e, b, "pos.X"), 1.);
    assert_eq!(read(&e, b, "pos.Y"), 2.);
    assert_eq!(read(&e, b, "rot.Y"), 30.);
    assert_eq!(read(&e, b, "pos.Z"), 0., "not in the preset, not touched");
    assert_eq!(e.history.undo.len(), undo + 1, "one undo step");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(read(&e, b, "pos.X"), 0.);
    assert_eq!(read(&e, b, "rot.Y"), 0.);
}

#[test]
fn a_preset_onto_nothing_it_holds_is_refused_and_records_nothing() {
    let (mut e, a, b) = two_items();
    let shown = vec![("Mesh".to_owned(), ChannelKey::new(a, "pos.X"))];
    let mut store = ChannelPresets::default();
    store
        .add(
            "Mesh",
            "X",
            true,
            channel_presets::capture(&e.scene, &shown),
        )
        .unwrap();
    let preset = store.of("Mesh")[0].clone();
    let undo = e.history.undo.len();
    assert!(apply(&mut e, &preset, keys(b, &["pos.Y"])).is_err());
    assert!(apply(&mut e, &preset, vec![]).is_err());
    // Loading values the item already has changes nothing: no step.
    apply(&mut e, &preset, keys(a, &["pos.X"])).unwrap();
    assert_eq!(e.history.undo.len(), undo);
}

#[test]
fn a_resolved_preset_undoes_small_edits_and_rejects_a_missing_target_atomically() {
    let (mut e, _, b) = two_items();
    let undo = e.history.undo.len();
    let run = |e: &mut Editor, channels: &str| {
        let line = format!(
            r#"operandi.channel.applyPreset preset:{{{{"name":"Test","channels":[{channels}]}}}}"#
        );
        command_line::run_line(e, &line).unwrap()
    };
    let value = 1e-12;
    let edit = format!(r#"["{b}:pos.X",{value}]"#);
    assert!(run(&mut e, &format!(r#"{edit},["{b}:missing",1]"#)).is_err());
    assert_eq!(read(&e, b, "pos.X"), 0.);
    assert_eq!(e.history.undo.len(), undo);
    run(&mut e, &edit).unwrap();
    assert_eq!(read(&e, b, "pos.X"), value);
    assert_eq!(e.history.undo.len(), undo + 1);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(read(&e, b, "pos.X"), 0.);
}

#[test]
fn applying_a_preset_to_a_keyed_channel_survives_reopening() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let key = ChannelKey::new(1, "pos.X");
    command_line::run_line(&mut e, "operandi.key.toggle channels:1:pos.X")
        .unwrap()
        .unwrap();
    let before = e.scene.clone();
    let preset =
        r#"operandi.channel.applyPreset preset:{{"name":"Moved","channels":[["1:pos.X",0.5]]}}"#;
    command_line::run_line(&mut e, preset).unwrap().unwrap();
    assert_eq!(animation::read(&e.scene, &key), Some(0.5));

    let saved = persistence::encode(&e.scene).unwrap();
    let reopened = persistence::decode(&saved).unwrap();
    assert_eq!(animation::read(&reopened, &key), Some(0.5));
    assert_eq!(persistence::encode(&reopened).unwrap(), saved);
    assert_eq!(
        e.scene.animation.channels[&key]
            .curve
            .value_at(e.scene.time.current),
        0.5
    );

    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene, before);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(persistence::encode(&e.scene).unwrap(), saved);
}

#[test]
fn a_resolved_preset_can_target_a_shader_layer_through_script_arguments() {
    use serde_json::json;
    let mut e = Editor::default();
    let layer = e.scene.shader_tree.material_for_tag("Default").unwrap();
    let key = ChannelKey::layer(layer, "diffuse_amount");
    let before = animation::read(&e.scene, &key).unwrap();
    let value = if before == 0.25 { 0.5 } else { 0.25 };
    let arguments = json!({
        "preset": {"name": "Diffuse", "channels": [[key.text(), value]]}
    });
    command_exec::run(
        &mut e,
        "operandi.channel.applyPreset",
        arguments.as_object().unwrap(),
    )
    .unwrap();
    assert_eq!(animation::read(&e.scene, &key), Some(value));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(animation::read(&e.scene, &key), Some(before));
}
