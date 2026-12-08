//! The simulation cache through the headless bridge: `scene_save` writes
//! `<scene>.opsim` beside the scene and `scene_load` reads it back, as the
//! app's Save and Open do (PHYS-Q06). Skipped in a build without physics.
use operandi_mcp::{Bridge, protocol};
use serde_json::{Value, json};

fn call(b: &mut Bridge, name: &str, arguments: Value) -> Result<Value, String> {
    let r = protocol::handle(
        b,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": name, "arguments": arguments}}),
    )
    .expect("a request gets a response");
    let result = &r["result"];
    if result["isError"] == json!(true) {
        Err(result["content"][0]["text"].as_str().unwrap().to_string())
    } else {
        Ok(result["structuredContent"].clone())
    }
}

fn command(b: &mut Bridge, name: &str, args: Value) -> Result<Value, String> {
    call(b, "command_run", json!({"command": name, "args": args}))
}

fn valid_frames(b: &mut Bridge) -> u64 {
    let out = command(b, "operandi.physics.query", json!({})).unwrap();
    let v: Value = serde_json::from_str(out["value"].as_str().unwrap()).unwrap();
    v["solvers"][0]["cache"]["valid"].as_u64().unwrap_or(0)
}

#[test]
fn a_saved_simulation_opens_again_without_simulating() {
    let mut b = Bridge::new();
    let cube = json!({"shape": "cube", "params": {"size": [1, 1, 1], "position": [0, 2, 0]}});
    call(&mut b, "primitive_add", cube).unwrap();
    if command(&mut b, "operandi.physics.makeDynamic", json!({})).is_err() {
        return; // no physics in this build
    }
    command(
        &mut b,
        "operandi.physics.solver.set",
        json!({"attr": "end", "value": 24}),
    )
    .unwrap();
    if let Err(e) = command(&mut b, "operandi.physics.simulate", json!({})) {
        assert!(e.contains("no physics"), "{e}");
        return; // a build without the physics feature
    }
    assert_eq!(valid_frames(&mut b), 25);
    let dir = std::env::temp_dir().join(format!("operandi-mcp-physics-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("drop.opscene");
    let path = path.to_str().unwrap();
    call(&mut b, "scene_save", json!({"path": path})).unwrap();
    assert!(dir.join("drop.opsim").exists(), "no cache beside the scene");
    let mut other = Bridge::new();
    call(&mut other, "scene_load", json!({"path": path})).unwrap();
    assert_eq!(valid_frames(&mut other), 25, "the cache came back");
    std::fs::remove_dir_all(&dir).unwrap();
}
