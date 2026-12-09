//! The resolved API 4 plan uses the regular headless command route.
use operandi_mcp::Bridge;
use serde_json::{Value, json};

fn run(bridge: &mut Bridge, command: &str, args: Value) -> Result<Value, String> {
    bridge.call("command_run", &json!({"command": command, "args": args}))
}

#[test]
fn kit_edit_replays_on_the_headless_bridge_without_an_enabled_kit() {
    let mut bridge = Bridge::new();
    run(&mut bridge, "item.create", json!({"type": "light.point"})).unwrap();
    let id = bridge.editor.scene.active().unwrap().id;
    let before = bridge.editor.scene.clone();
    let plan = json!({"operations": [{
        "kind": "attach", "item": id, "package": "loom.profile",
        "record": {"version": 1, "data": {"gain": 0.5, "unknown": {"notes": [true]}}}
    }]});
    run(&mut bridge, "operandi.kit.edit", json!({"plan": plan})).unwrap();
    let gain = run(
        &mut bridge,
        "item.channel",
        json!({"item": id, "name": "loom.profile.gain", "value": "?"}),
    )
    .unwrap();
    assert_eq!(gain["value"], "0.5");
    let after = bridge.editor.scene.clone();
    assert!(after != before);
    let bytes = operandi_core::persistence::encode(&after).unwrap();
    let reopened = operandi_core::persistence::decode(&bytes).unwrap();
    let package = reopened
        .item(id)
        .unwrap()
        .common
        .kit_packages
        .get("loom.profile")
        .unwrap();
    assert_eq!(package.data["unknown"], json!({"notes": [true]}));
    bridge.call("undo", &json!({})).unwrap();
    assert!(bridge.editor.scene == before);
    bridge.call("redo", &json!({})).unwrap();
    assert!(bridge.editor.scene == after);
    let mark = bridge.editor.history.history_mark;
    assert!(run(&mut bridge, "operandi.kit.edit", json!({"plan": plan})).is_err());
    assert_eq!(bridge.editor.history.history_mark, mark);
}
