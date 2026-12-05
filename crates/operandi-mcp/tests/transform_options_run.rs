//! `tool_run`'s `transform_options` (spec transform-parity-2026-12-03
//! TX-01..TX-07): the Transform switches refuse a part that's off, and
//! Negative Scale decides whether a negative factor stops at 0 or mirrors.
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

/// A bridge holding a 2 m quad on the XZ plane, x 0..2, all selected.
fn quad(tag: &str) -> Bridge {
    let dir = std::env::temp_dir().join(format!("operandi-xfo-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("quad.opscene");
    let scene = json!({"format": "Operandi", "version": 1, "scene": {"items": [{
        "id": 1, "name": "Quad", "visible": true,
        "transform": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
        "mesh": {"vertices": [[0, 0, 0], [0, 0, 1], [2, 0, 1], [2, 0, 0]],
                 "faces": [{"vertices": [0, 1, 2, 3], "uv": null, "material": "Default", "smooth": false}]}
    }], "next_id": 2,
        "selection": {"item": 1, "mode": "Polygon", "vertices": [], "edges": [], "faces": [0]},
        "workplane": {"fixed": true, "plane": 0, "center": [0, 0, 0]}}});
    std::fs::write(&path, scene.to_string()).unwrap();
    let mut b = Bridge::new();
    call(&mut b, "scene_load", json!({"path": path})).unwrap();
    b
}

fn xs(b: &mut Bridge) -> Vec<f64> {
    let mesh = call(b, "mesh_get", json!({"edges": false})).unwrap();
    mesh["vertices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p[0].as_f64().unwrap())
        .collect()
}

#[test]
fn a_switched_off_part_refuses_its_values() {
    let mut b = quad("off");
    let err = call(
        &mut b,
        "tool_run",
        json!({"tool": "Transform", "params": {
            "transform_options": {"translate": false}, "delta": [1, 0, 0]}}),
    )
    .unwrap_err();
    assert!(err.contains("Turn on Translate first"), "{err}");
    assert_eq!(xs(&mut b), vec![0., 0., 2., 2.]);
    // Rotate off doesn't stop a move.
    call(
        &mut b,
        "tool_run",
        json!({"tool": "Transform", "params": {
            "transform_options": {"rotate": false}, "delta": [1, 0, 0]}}),
    )
    .unwrap();
    assert_eq!(xs(&mut b), vec![1., 1., 3., 3.]);
}

#[test]
fn negative_scale_stops_at_zero_or_mirrors() {
    // TX-04: off, Scale X -100 % clamps to 0 about the centre (x = 1).
    let mut b = quad("clamp");
    call(
        &mut b,
        "tool_run",
        json!({"tool": "Transform", "params": {"scale_delta": [-1, 1, 1]}}),
    )
    .unwrap();
    assert!(xs(&mut b).iter().all(|x| (x - 1.).abs() < 1e-9));
    // On, it mirrors: 0..2 about 1 is still 0..2, with the ends swapped.
    let mut b = quad("mirror");
    call(
        &mut b,
        "tool_run",
        json!({"tool": "Transform", "params": {
            "transform_options": {"negative_scale": true}, "scale_delta": [-1, 1, 1]}}),
    )
    .unwrap();
    let got = xs(&mut b);
    for (x, want) in got.iter().zip([2., 2., 0., 0.]) {
        assert!((x - want).abs() < 1e-9, "{got:?}");
    }
}

#[test]
fn an_option_the_tool_lacks_is_refused() {
    let mut b = quad("lacks");
    let err = call(
        &mut b,
        "tool_run",
        json!({"tool": "TransformMove", "params": {
            "transform_options": {"negative_scale": true}, "delta": [1, 0, 0]}}),
    )
    .unwrap_err();
    assert!(err.contains("no transform option negative_scale"), "{err}");
}
