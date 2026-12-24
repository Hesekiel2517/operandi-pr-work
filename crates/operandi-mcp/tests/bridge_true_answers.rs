//! What the bridge says about a scene is what the scene shows: bounds and
//! counts of parts made of Mesh Operations, item kinds, the falloffs a
//! step uses, tool names and where a render went. Found building models
//! through the bridge (skills test, 2026-12-24).
use operandi_mcp::Bridge;
use serde_json::{Value, json};
use std::path::Path;

fn call(b: &mut Bridge, tool: &str, args: Value) -> Value {
    b.call(tool, &args)
        .unwrap_or_else(|e| panic!("{tool}: {e}"))
}

fn command(b: &mut Bridge, name: &str, args: Value) -> Value {
    call(b, "command_run", json!({"command": name, "args": args}))
}

fn active(b: &mut Bridge) -> u64 {
    call(b, "scene_info", json!({}))["selection"]["item"]
        .as_u64()
        .unwrap()
}

fn info(b: &mut Bridge, id: u64) -> Value {
    call(b, "scene_info", json!({}))["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == id)
        .unwrap()
        .clone()
}

fn close(v: &Value, want: [f64; 3]) -> bool {
    (0..3).all(|k| v[k].as_f64().is_some_and(|x| (x - want[k]).abs() < 1e-9))
}

/// A mesh item with an empty Base Mesh and a cube step; its id.
fn stack_only_part(b: &mut Bridge) -> u64 {
    command(b, "mesh.new", json!({}));
    command(b, "meshop.create", json!({"type": "prim.cube.item"}));
    active(b)
}

#[test]
fn a_part_made_only_of_mesh_operations_has_bounds_and_counts() {
    let mut b = Bridge::new();
    let id = stack_only_part(&mut b);
    // As a script leaves it: Items mode, another item active.
    command(&mut b, "mesh.new", json!({}));
    call(&mut b, "select", json!({"mode": "item"}));
    let part = info(&mut b, id);
    assert!(close(&part["bounds"]["size"], [1.0, 1.0, 1.0]), "{part}");
    assert_eq!(part["faces"], 0, "the Base Mesh is empty");
    assert_eq!(
        part["evaluated"],
        json!({"vertices": 8, "edges": 12, "faces": 6})
    );
    let got = call(&mut b, "item_get", json!({"item": id}));
    assert_eq!(got["mesh"]["evaluated"]["faces"], 6, "{got}");
}

#[test]
fn bounds_are_the_steps_result_not_the_base_meshs() {
    let mut b = Bridge::new();
    call(&mut b, "primitive_add", json!({"shape": "cube"}));
    let id = active(&mut b);
    command(&mut b, "meshop.create", json!({"type": "poly.bevel.item"}));
    let steps = call(&mut b, "item_get", json!({"item": id}))["mesh_stack"].clone();
    let op = steps[0]["op"].as_str().unwrap().to_owned();
    call(
        &mut b,
        "meshop_set",
        json!({"op": op, "values": {"shift": 0.5, "group": false}}),
    );
    call(&mut b, "select", json!({"mode": "item"}));
    let part = info(&mut b, id);
    assert!(close(&part["bounds"]["size"], [2.0, 2.0, 2.0]), "{part}");
}

#[test]
fn falloffs_and_the_environment_are_not_called_meshes() {
    let mut b = Bridge::new();
    let id = stack_only_part(&mut b);
    command(&mut b, "meshop.create", json!({"type": "poly.bevel.item"}));
    command(&mut b, "meshop.falloffAdd", json!({"type": "linear"}));
    let all = call(&mut b, "scene_info", json!({}));
    let mut kinds: Vec<&str> = all["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["kind"].as_str().unwrap())
        .collect();
    kinds.sort_unstable();
    assert!(kinds.contains(&"falloff"), "{kinds:?}");
    let meshes = kinds.iter().filter(|k| **k == "mesh").count();
    let listed = call(&mut b, "scene_info", json!({"kind": "mesh"}));
    assert_eq!(listed["items"].as_array().unwrap().len(), meshes);
    for i in all["items"].as_array().unwrap() {
        let name = i["name"].as_str().unwrap();
        assert!(
            i["kind"] != "mesh" || !(name.contains("Falloff") || name.contains("Environment")),
            "{i}"
        );
    }
    // item_get shows which falloff the step uses.
    let got = call(&mut b, "item_get", json!({"item": id}));
    let steps = got["mesh_stack"].as_array().unwrap();
    let rows = steps[1]["falloffs"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{got}");
    let falloff = rows[0]["falloff"].as_u64().unwrap();
    assert_eq!(info(&mut b, falloff)["kind"], "falloff");
    assert_eq!(rows[0]["enable"], true);
}

#[test]
fn an_unknown_tool_is_answered_with_the_names_there_are() {
    let mut b = Bridge::new();
    let why = b
        .call("tool_run", &json!({"tool": "Bevel", "params": {}}))
        .unwrap_err();
    assert!(why.contains("Bevel") && why.contains("poly.bevel"), "{why}");
}

#[test]
fn a_render_says_the_whole_path_it_writes() {
    let args = json!({"path": "shots/front.png"});
    let request = operandi_mcp::render::request(args.as_object().unwrap()).unwrap();
    assert!(request.path.is_absolute(), "{:?}", request.path);
    assert!(request.path.ends_with(Path::new("shots/front.png")));
}

/// Second list from the skills test (2026-12-24): an instance of a part
/// made of Mesh Operations was reported at its Base Mesh's size.
#[test]
fn an_instance_of_a_mesh_stack_part_has_the_parts_bounds() {
    let mut b = Bridge::new();
    let id = stack_only_part(&mut b);
    b.editor
        .dispatch(operandi_core::Command::Mode(operandi_core::Mode::Item))
        .unwrap();
    b.editor
        .dispatch(operandi_core::Command::InstanceItems)
        .unwrap();
    let copy = active(&mut b);
    assert_ne!(copy, id);
    let part = info(&mut b, copy);
    assert!(close(&part["bounds"]["size"], [1.0, 1.0, 1.0]), "{part}");
}

/// Every editing answer names the item it worked on.
#[test]
fn answers_name_the_active_item() {
    let mut b = Bridge::new();
    let made = call(&mut b, "primitive_add", json!({"shape": "cube"}));
    let id = active(&mut b);
    assert_eq!(made["active"]["name"], info(&mut b, id)["name"], "{made}");
}

/// polygon_type sets; toggle switches over. Asking twice changes nothing.
#[test]
fn subdivision_set_makes_polygons_a_type_whatever_they_were() {
    let mut b = Bridge::new();
    call(&mut b, "primitive_add", json!({"shape": "cube"}));
    let id = active(&mut b);
    let polygons = |b: &mut Bridge, kind: &str| {
        let got = call(b, "item_get", json!({"item": id}));
        got["subdivision"][format!("{kind}_polygons")]
            .as_u64()
            .unwrap()
    };
    for _ in 0..2 {
        call(
            &mut b,
            "subdivision_set",
            json!({"polygon_type": "catmull_clark"}),
        );
        assert_eq!(polygons(&mut b, "catmull_clark"), 6);
    }
    let undo = b.editor.history.undo.len();
    call(
        &mut b,
        "subdivision_set",
        json!({"polygon_type": "subdivision", "subdivision_level": 3}),
    );
    assert_eq!(polygons(&mut b, "subdivision"), 6);
    assert_eq!(b.editor.history.undo.len(), undo + 1, "one step");
    call(&mut b, "subdivision_set", json!({"polygon_type": "face"}));
    assert_eq!(polygons(&mut b, "face"), 6);
    let bad = json!({"polygon_type": "face", "toggle": "subdivision"});
    assert!(b.call("subdivision_set", &bad).is_err());
    let bad = json!({"polygon_type": "round"});
    assert!(b.call("subdivision_set", &bad).is_err());
}

#[test]
fn a_cylinder_takes_an_axis() {
    let mut b = Bridge::new();
    call(
        &mut b,
        "primitive_add",
        json!({"shape": "cylinder", "params": {"axis": "x", "radius": [2.0, 0.5, 0.5]}}),
    );
    let id = active(&mut b);
    let mesh = b.editor.scene.item(id).unwrap().mesh.open().clone();
    let ends = |v: glam::DVec3| (v.x.abs() - 2.0).abs() < 1e-9;
    assert!(mesh.vertices.iter().all(|&v| ends(v)), "two rings along X");
    // The next call without one is upright again.
    call(&mut b, "scene_new", json!({}));
    call(&mut b, "primitive_add", json!({"shape": "cylinder"}));
    let id = active(&mut b);
    let mesh = b.editor.scene.item(id).unwrap().mesh.open().clone();
    assert!(
        mesh.vertices
            .iter()
            .all(|v| (v.y.abs() - 0.75).abs() < 1e-9)
    );
}

/// A direct edit refused because of the Mesh Stack names the command that
/// opens the Base Mesh.
#[test]
fn a_refused_edit_on_a_mesh_stack_names_the_way_in() {
    let mut b = Bridge::new();
    stack_only_part(&mut b);
    let why = b
        .call("primitive_add", &json!({"shape": "cube"}))
        .unwrap_err();
    assert!(why.contains("deformer.selectBaseMesh"), "{why}");
}
