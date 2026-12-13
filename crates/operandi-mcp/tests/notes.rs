//! `notes_list` / `note_set` (notes.rs): item Notes as review notes with
//! an open/done status.
use operandi_mcp::Bridge;
use serde_json::{Value, json};

fn call(b: &mut Bridge, tool: &str, args: Value) -> Value {
    b.call(tool, &args)
        .unwrap_or_else(|e| panic!("{tool}: {e}"))
}

fn cube(b: &mut Bridge, name: &str) -> u64 {
    call(b, "command_run", json!({"command": "mesh.new"}));
    call(
        b,
        "command_run",
        json!({"command": "item.name", "args": {"name": name}}),
    );
    call(b, "primitive_add", json!({"shape": "cube"}));
    call(b, "scene_info", json!({}))["selection"]["item"]
        .as_u64()
        .unwrap()
}

#[test]
fn a_note_is_written_listed_and_closed() {
    let mut b = Bridge::new();
    let chair = cube(&mut b, "Armchair");
    let lamp = cube(&mut b, "FloorLamp");
    assert_eq!(call(&mut b, "notes_list", json!({}))["open"], 0);
    call(
        &mut b,
        "note_set",
        json!({"item": chair, "title": "Backrest", "lines": "5 cm higher\nlike reference 3"}),
    );
    call(
        &mut b,
        "note_set",
        json!({"item": lamp, "title": "Shade", "lines": ["wider"], "status": "done"}),
    );
    let all = call(&mut b, "notes_list", json!({}));
    assert_eq!(all["open"], 1);
    let first = &all["notes"][0];
    assert_eq!(first["item"], chair);
    assert_eq!(first["status"], "open");
    assert_eq!(first["lines"], json!(["5 cm higher", "like reference 3"]));
    assert_eq!(all["notes"][1]["status"], "done");
    // The same Notes the app shows: title and lines on the item.
    let notes = b
        .editor
        .scene
        .item(chair)
        .unwrap()
        .common
        .extras
        .notes
        .clone()
        .unwrap();
    assert_eq!(notes.title, "Backrest");
    // Closing is one undo step; undo reopens it.
    call(&mut b, "note_set", json!({"item": chair, "status": "done"}));
    assert_eq!(
        call(&mut b, "notes_list", json!({"status": "open"}))["notes"],
        json!([])
    );
    call(&mut b, "undo", json!({}));
    assert_eq!(
        call(&mut b, "notes_list", json!({"status": "open"}))["notes"][0]["item"],
        chair
    );
}

#[test]
fn writing_lines_reopens_and_replaces_them() {
    let mut b = Bridge::new();
    let chair = cube(&mut b, "Armchair");
    call(
        &mut b,
        "note_set",
        json!({"item": chair, "title": "Legs", "lines": "thinner\ndarker", "status": "done"}),
    );
    call(
        &mut b,
        "note_set",
        json!({"item": chair, "lines": ["still too thick"]}),
    );
    let n = &call(&mut b, "notes_list", json!({}))["notes"][0];
    assert_eq!(n["status"], "open");
    assert_eq!(n["title"], "Legs");
    assert_eq!(n["lines"], json!(["still too thick"]));
    // remove takes Notes and status away in one step.
    call(&mut b, "note_set", json!({"item": chair, "remove": true}));
    assert_eq!(call(&mut b, "notes_list", json!({}))["notes"], json!([]));
    let tags = &b.editor.scene.item(chair).unwrap().common.extras.tags;
    assert!(tags.is_empty(), "{tags:?}");
}

#[test]
fn notes_without_a_status_count_as_open() {
    let mut b = Bridge::new();
    let chair = cube(&mut b, "Armchair");
    call(
        &mut b,
        "note_set",
        json!({"item": chair, "title": "Seat", "status": "done"}),
    );
    // Notes added in the app carry no status tag.
    call(
        &mut b,
        "command_run",
        json!({"command": "item.channel", "args": {"item": chair, "name": "tag:note.status", "value": ""}}),
    );
    assert_eq!(
        call(&mut b, "notes_list", json!({}))["notes"][0]["status"],
        "open"
    );
}

#[test]
fn a_note_pinned_to_a_spot_sits_there_under_its_item() {
    let mut b = Bridge::new();
    let chair = cube(&mut b, "Armchair");
    call(
        &mut b,
        "command_run",
        json!({"command": "item.transform", "args": {"item": chair, "translation": [2.0, 0.0, 0.0]}}),
    );
    let answer = call(
        &mut b,
        "note_set",
        json!({"item": chair, "at": [2.0, 0.5, 0.5], "title": "Armrest", "lines": "rounder"}),
    );
    let pin = answer["selection"]["item"].as_u64().unwrap();
    assert_ne!(pin, chair);
    let n = &call(&mut b, "notes_list", json!({}))["notes"][0];
    assert_eq!(n["item"], pin);
    assert_eq!(n["about"], chair);
    assert_eq!(n["pinned"], true);
    assert_eq!(n["name"], "Note: Armchair");
    let p = n["position"].as_array().unwrap();
    for (k, want) in [2.0, 0.5, 0.5].iter().enumerate() {
        assert!((p[k].as_f64().unwrap() - want).abs() < 1e-9, "{n}");
    }
    // Moving the item carries the pin along.
    call(
        &mut b,
        "command_run",
        json!({"command": "item.transform", "args": {"item": chair, "translation": [2.0, 1.0, 0.0]}}),
    );
    let p = call(&mut b, "notes_list", json!({}))["notes"][0]["position"].clone();
    assert!((p[1].as_f64().unwrap() - 1.5).abs() < 1e-9, "{p}");
    // One undo step takes the pin away again.
    call(&mut b, "undo", json!({}));
    call(&mut b, "undo", json!({}));
    assert!(b.editor.scene.item(pin).is_none());
}

#[test]
fn clearing_removes_done_pins_and_notes_only() {
    let mut b = Bridge::new();
    let chair = cube(&mut b, "Armchair");
    let lamp = cube(&mut b, "FloorLamp");
    let done_pin = call(
        &mut b,
        "note_set",
        json!({"item": chair, "at": [0.0, 0.5, 0.0], "title": "Back", "status": "done"}),
    )["selection"]["item"]
        .as_u64()
        .unwrap();
    let open_pin = call(
        &mut b,
        "note_set",
        json!({"item": chair, "at": [0.5, 0.0, 0.0], "title": "Leg"}),
    )["selection"]["item"]
        .as_u64()
        .unwrap();
    call(
        &mut b,
        "note_set",
        json!({"item": lamp, "title": "Shade", "status": "done"}),
    );
    call(&mut b, "notes_clear", json!({}));
    let scene = &b.editor.scene;
    assert!(scene.item(done_pin).is_none());
    assert!(scene.item(open_pin).is_some());
    assert!(scene.item(lamp).unwrap().common.extras.notes.is_none());
    assert!(scene.item(chair).is_some());
    let left = call(&mut b, "notes_list", json!({}));
    assert_eq!(left["notes"].as_array().unwrap().len(), 1, "{left}");
    assert!(
        b.call("notes_clear", &json!({}))
            .unwrap_err()
            .contains("No done notes")
    );
    // One undo brings both back.
    call(&mut b, "undo", json!({}));
    assert_eq!(
        call(&mut b, "notes_list", json!({}))["notes"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
}

#[test]
fn bad_requests_say_what_is_wrong() {
    let mut b = Bridge::new();
    let chair = cube(&mut b, "Armchair");
    let err = |b: &mut Bridge, args: Value| b.call("note_set", &args).unwrap_err();
    assert!(err(&mut b, json!({"item": chair})).contains("Give title"));
    assert!(err(&mut b, json!({"item": chair, "status": "done"})).contains("no notes"));
    assert!(err(&mut b, json!({"item": 999, "title": "x"})).contains("No item 999"));
    let ten: Vec<String> = (0..10).map(|k| k.to_string()).collect();
    assert!(
        err(&mut b, json!({"item": chair, "lines": ten})).contains("nine")
            || err(&mut b, json!({"item": chair, "lines": ten})).contains("9 lines")
    );
    assert!(
        err(
            &mut b,
            json!({"item": chair, "title": "x", "status": "maybe"})
        )
        .contains("open or done")
    );
    assert!(
        b.call("notes_list", &json!({"status": "maybe"}))
            .unwrap_err()
            .contains("open, done or all")
    );
}

#[test]
fn an_unpinned_note_sits_in_the_middle_of_its_geometry() {
    let mut b = Bridge::new();
    call(&mut b, "command_run", json!({"command": "mesh.new"}));
    call(
        &mut b,
        "primitive_add",
        json!({"shape": "cube", "params": {"size": [1.0, 1.0, 1.0], "position": [1.5, 0.5, 0.0]}}),
    );
    let ball = call(&mut b, "scene_info", json!({}))["selection"]["item"]
        .as_u64()
        .unwrap();
    call(
        &mut b,
        "note_set",
        json!({"item": ball, "title": "Rounder"}),
    );
    // The item stays at the origin; its geometry was moved.
    let p = call(&mut b, "notes_list", json!({}))["notes"][0]["position"].clone();
    let p: Vec<f64> = p
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    assert!(
        (p[0] - 1.5).abs() < 1e-9 && (p[1] - 0.5).abs() < 1e-9 && p[2].abs() < 1e-9,
        "{p:?}"
    );
}
