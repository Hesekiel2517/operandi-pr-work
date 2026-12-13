//! Camera Markup through the bridge (markup.rs, core camera_markup.rs):
//! assign, draw, hold, erase, save, read back, undo, save/reopen.
use operandi_mcp::Bridge;
use serde_json::{Value, json};

fn call(b: &mut Bridge, tool: &str, args: Value) -> Value {
    b.call(tool, &args)
        .unwrap_or_else(|e| panic!("{tool}: {e}"))
}

fn edit(b: &mut Bridge, args: Value) -> Value {
    call(b, "markup_edit", args)
}

fn camera(b: &mut Bridge) -> u64 {
    call(
        b,
        "command_run",
        json!({"command": "item.create", "args": {"type": "camera"}}),
    );
    call(b, "scene_info", json!({}))["selection"]["item"]
        .as_u64()
        .unwrap()
}

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("markup-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A PNG's size and RGBA pixels.
fn read_png(path: &str) -> ((u32, u32), Vec<u8>) {
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(path).unwrap()));
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut buf).unwrap();
    buf.truncate(info.buffer_size());
    ((info.width, info.height), buf)
}

fn pixel(img: &((u32, u32), Vec<u8>), x: u32, y: u32) -> [u8; 4] {
    let at = ((y * img.0.0 + x) * 4) as usize;
    img.1[at..at + 4].try_into().unwrap()
}

fn line(frame: i64) -> Value {
    json!({"camera": null, "action": "stroke", "frame": frame,
           "stroke": {"points": [[0.25, 0.5], [0.75, 0.5]], "color": [0.0, 1.0, 0.0], "size": 8.0}})
}

#[test]
fn strokes_hold_and_show_on_later_frames() {
    let mut b = Bridge::new();
    let cam = camera(&mut b);
    let dir = temp("hold");
    let path = dir.join("mk_####.png");
    edit(
        &mut b,
        json!({"camera": cam, "action": "assign", "resolution": [64, 32], "path": path}),
    );
    edit(&mut b, line(10));
    let at = |b: &mut Bridge, f: i64| call(b, "markup_get", json!({"frame": f}));
    assert_eq!(at(&mut b, 10)["strokes"].as_array().unwrap().len(), 1);
    // Hold 1: only its own frame.
    assert!(at(&mut b, 11)["shown_frame"].is_null());
    edit(&mut b, json!({"action": "hold", "frames": 3}));
    assert_eq!(at(&mut b, 12)["shown_frame"], 10);
    assert!(at(&mut b, 13)["shown_frame"].is_null());
    edit(&mut b, json!({"action": "frame_hold", "on": true}));
    assert_eq!(at(&mut b, 500)["shown_frame"], 10);
    assert!(at(&mut b, 9)["shown_frame"].is_null());
    let r = at(&mut b, 10);
    assert_eq!(
        r["frames"][0]["file"],
        dir.join("mk_0010.png").to_str().unwrap()
    );
}

#[test]
fn a_drawing_saves_as_a_transparent_png_with_the_stroke_in_it() {
    let mut b = Bridge::new();
    let cam = camera(&mut b);
    let dir = temp("save");
    edit(
        &mut b,
        json!({"camera": cam, "action": "assign", "resolution": [64, 32], "path": dir.join("mk_##.png")}),
    );
    edit(&mut b, line(3));
    let saved = call(&mut b, "markup_save", json!({}));
    let file = saved["files"][0]["file"].as_str().unwrap().to_owned();
    assert!(file.ends_with("mk_03.png"), "{file}");
    let img = read_png(&file);
    assert_eq!(img.0, (64, 32));
    // Middle of the line: opaque green; a corner: clear.
    assert_eq!(pixel(&img, 32, 16), [0, 255, 0, 255]);
    assert_eq!(pixel(&img, 1, 1)[3], 0);
    // markup_get writes the shown drawing too.
    let png = dir.join("shown.png");
    call(&mut b, "markup_get", json!({"frame": 3, "png": png}));
    assert_eq!(
        pixel(&read_png(png.to_str().unwrap()), 32, 16),
        [0, 255, 0, 255]
    );
}

#[test]
fn erase_clear_undo_and_reopen() {
    let mut b = Bridge::new();
    let cam = camera(&mut b);
    let dir = temp("undo");
    edit(
        &mut b,
        json!({"camera": cam, "action": "assign", "resolution": [16, 16], "path": dir.join("m.png")}),
    );
    edit(&mut b, line(1));
    edit(&mut b, line(1));
    edit(&mut b, json!({"action": "erase", "frame": 1, "index": 0}));
    assert_eq!(
        call(&mut b, "markup_get", json!({"frame": 1}))["strokes"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    // Saved and opened again, the drawing is still there.
    let scene = dir.join("s.opscene");
    call(&mut b, "scene_save", json!({"path": scene}));
    let mut again = Bridge::new();
    call(&mut again, "scene_load", json!({"path": scene}));
    assert_eq!(
        call(&mut again, "markup_get", json!({"frame": 1}))["strokes"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    edit(&mut b, json!({"action": "clear", "frame": 1}));
    assert_eq!(
        call(&mut b, "markup_get", json!({"frame": 1}))["frames"],
        json!([])
    );
    call(&mut b, "undo", json!({}));
    assert_eq!(
        call(&mut b, "markup_get", json!({"frame": 1}))["strokes"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    edit(&mut b, json!({"action": "remove"}));
    assert!(
        b.call("markup_get", &json!({}))
            .unwrap_err()
            .contains("No camera has Markup")
    );
}

#[test]
fn bad_requests_say_what_is_wrong() {
    let mut b = Bridge::new();
    let cam = camera(&mut b);
    let err = |b: &mut Bridge, args: Value| b.call("markup_edit", &args).unwrap_err();
    assert!(
        err(
            &mut b,
            json!({"camera": cam, "action": "stroke", "stroke": {"points": [[0.1, 0.1]]}})
        )
        .contains("Assign Markup")
    );
    assert!(
        err(
            &mut b,
            json!({"camera": cam, "action": "assign", "resolution": [0, 10], "path": "/tmp/x.png"})
        )
        .contains("resolution")
    );
    edit(
        &mut b,
        json!({"camera": cam, "action": "assign", "resolution": [8, 8], "path": "/tmp/x.png"}),
    );
    assert!(
        err(
            &mut b,
            json!({"camera": cam, "action": "stroke", "frame": 1, "stroke": {"points": []}})
        )
        .contains("1 to")
    );
    assert!(
        err(
            &mut b,
            json!({"camera": cam, "action": "erase", "frame": 1, "index": 0})
        )
        .contains("No drawing")
    );
    assert!(
        err(
            &mut b,
            json!({"camera": cam, "action": "hold", "frames": 0})
        )
        .contains("at least 1")
    );
    assert!(err(&mut b, json!({"camera": cam, "action": "paint"})).contains("assign, stroke"));
    call(&mut b, "command_run", json!({"command": "mesh.new"}));
    let mesh = call(&mut b, "scene_info", json!({}))["selection"]["item"]
        .as_u64()
        .unwrap();
    assert!(err(&mut b, json!({"camera": mesh, "action": "remove"})).contains("not a camera"));
}

#[test]
fn a_text_is_written_and_read_back() {
    let mut b = Bridge::new();
    let cam = camera(&mut b);
    let dir = temp("text");
    edit(
        &mut b,
        json!({"camera": cam, "action": "assign", "resolution": [200, 100], "path": dir.join("t_####.png")}),
    );
    edit(
        &mut b,
        json!({"action": "stroke", "frame": 1, "stroke": {"points": [[0.1, 0.1]], "text": "Lamp higher"}}),
    );
    let png = dir.join("t.png");
    let r = call(&mut b, "markup_get", json!({"frame": 1, "png": png}));
    let s = &r["strokes"][0];
    assert_eq!(s["text"], "Lamp higher", "{r}");
    assert_eq!(s["size"], 32.0, "a text's default size is to the em");
    let img = read_png(png.to_str().unwrap());
    let lit = (0..100u32)
        .flat_map(|y| (0..200u32).map(move |x| (x, y)))
        .filter(|&(x, y)| pixel(&img, x, y)[3] > 128)
        .count();
    assert!(lit > 50, "the PNG holds the lettering: {lit}");
    // A line has no text key.
    edit(&mut b, line(1));
    let r = call(&mut b, "markup_get", json!({"frame": 1}));
    assert!(r["strokes"][1].get("text").is_none(), "{r}");
}
