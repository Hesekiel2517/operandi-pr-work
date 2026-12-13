//! Camera Markup for agents: read what a person drew on a camera's view
//! (strokes and pictures per frame), draw on it, and save the pictures.
//! A drawing marks where a change is wanted; render from the same camera
//! and lay the picture over the render to see what it points at.
use crate::bridge::Result;
use operandi_core::camera_light::CameraEdit;
use operandi_core::camera_markup::{self, Markup, MarkupEdit, Stroke};
use operandi_core::{Command, Editor};
use serde_json::{Map, Value, json};

fn camera_id(e: &Editor, args: &Map<String, Value>) -> Result<u64> {
    let id = match args.get("camera").filter(|v| !v.is_null()) {
        Some(v) => v.as_u64().ok_or("camera is an item id")?,
        None => e
            .scene
            .items
            .iter()
            .find(|i| i.camera.as_ref().is_some_and(|c| c.markup.is_some()))
            .map(|i| i.id)
            .ok_or("No camera has Markup; pass camera")?,
    };
    match e.scene.item(id) {
        Some(i) if i.camera.is_some() => Ok(id),
        Some(_) => Err(format!("Item {id} is not a camera")),
        None => Err(format!("No item {id}")),
    }
}

fn markup(e: &Editor, id: u64) -> Result<&Markup> {
    e.scene
        .item(id)
        .and_then(|i| i.camera.as_ref())
        .and_then(|c| c.markup.as_ref())
        .ok_or_else(|| format!("Camera {id} has no Markup; assign it first"))
}

fn frame_arg(e: &Editor, args: &Map<String, Value>) -> Result<i32> {
    match args.get("frame").filter(|v| !v.is_null()) {
        Some(v) => v
            .as_i64()
            .and_then(|f| i32::try_from(f).ok())
            .ok_or_else(|| "frame is a whole number".into()),
        None => i32::try_from(e.scene.time.current_frame())
            .map_err(|_| "Current frame out of range".into()),
    }
}

fn stroke_json(s: &Stroke) -> Value {
    let mut v = json!({"color": s.color, "size": s.size, "points": s.points});
    if let Some(text) = &s.text {
        v["text"] = json!(text);
    }
    v
}

/// `markup_get`: a camera's Markup, the drawing shown at a frame, and
/// optionally that drawing as a PNG.
pub fn markup_get(e: &Editor, args: &Map<String, Value>) -> Result<Value> {
    crate::commands::check_keys("markup_get", args, &["camera", "frame", "png"])?;
    let id = camera_id(e, args)?;
    let m = markup(e, id)?;
    let frame = frame_arg(e, args)?;
    let shown = m.shown(frame);
    let mut out = json!({
        "camera": id,
        "resolution": m.resolution,
        "path": m.path,
        "frame_hold": m.frame_hold,
        "hold": m.hold,
        "frames": m.frames.iter().map(|(f, s)| json!({"frame": f, "strokes": s.len(), "file": m.file_for(*f)})).collect::<Vec<_>>(),
        "frame": frame,
        "shown_frame": m.shown_frame(frame),
        "strokes": shown.iter().map(stroke_json).collect::<Vec<_>>(),
    });
    if let Some(path) = args.get("png").and_then(Value::as_str) {
        let rgba = camera_markup::rasterize(shown, m.resolution);
        camera_markup::write_png(path, &rgba, m.resolution)?;
        out["png"] = json!(path);
    }
    Ok(out)
}

fn stroke_arg(v: &Value) -> Result<Stroke> {
    let points = v
        .get("points")
        .and_then(Value::as_array)
        .ok_or("stroke needs points: [[x, y], ...] in the camera frame, 0..1 from the top left")?
        .iter()
        .map(|p| {
            let a = p.as_array().filter(|a| a.len() == 2);
            match a.and_then(|a| Some([a[0].as_f64()?, a[1].as_f64()?])) {
                Some(p) => Ok(p),
                None => Err("stroke points are [x, y] pairs".to_string()),
            }
        })
        .collect::<Result<Vec<_>>>()?;
    let color = match v.get("color") {
        None | Some(Value::Null) => [1.0, 0.0, 0.0],
        Some(c) => {
            let a = c
                .as_array()
                .filter(|a| a.len() == 3)
                .ok_or("color is [r, g, b], 0..1")?;
            let n = |k: usize| a[k].as_f64().ok_or("color is [r, g, b], 0..1");
            [n(0)?, n(1)?, n(2)?]
        }
    };
    let text = v.get("text").and_then(Value::as_str).map(str::to_owned);
    // Text is measured to the em; a line's 4 px would be unreadable.
    let size = v
        .get("size")
        .and_then(Value::as_f64)
        .unwrap_or(if text.is_some() { 32.0 } else { 4.0 });
    Ok(Stroke {
        color,
        size,
        points,
        text,
    })
}

/// One `markup_edit` action as a Markup change.
fn edit_of(e: &Editor, args: &Map<String, Value>) -> Result<MarkupEdit> {
    let action = args
        .get("action")
        .and_then(Value::as_str)
        .ok_or("action is required")?;
    let frame = || frame_arg(e, args);
    Ok(match action {
        "assign" => {
            let res = args
                .get("resolution")
                .and_then(Value::as_array)
                .filter(|a| a.len() == 2);
            let res = res
                .and_then(|a| {
                    Some([
                        u32::try_from(a[0].as_u64()?).ok()?,
                        u32::try_from(a[1].as_u64()?).ok()?,
                    ])
                })
                .ok_or("assign needs resolution: [width, height] pixels")?;
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or("assign needs path: where Save writes, e.g. /shots/markup_####.png")?;
            MarkupEdit::Assign {
                resolution: res,
                path: path.to_owned(),
            }
        }
        "stroke" => MarkupEdit::Stroke {
            frame: frame()?,
            stroke: stroke_arg(args.get("stroke").ok_or("stroke action needs stroke")?)?,
        },
        "erase" => {
            let index = args
                .get("index")
                .and_then(Value::as_u64)
                .ok_or("erase needs index: the stroke's place on the frame")?;
            MarkupEdit::Erase {
                frame: frame()?,
                index: index as usize,
            }
        }
        "clear" => MarkupEdit::Clear(frame()?),
        "frame_hold" => MarkupEdit::FrameHold(
            args.get("on")
                .and_then(Value::as_bool)
                .ok_or("frame_hold needs on: true or false")?,
        ),
        "hold" => {
            let n = args
                .get("frames")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok());
            MarkupEdit::Hold(n.ok_or("hold needs frames: how many frames a drawing shows")?)
        }
        "remove" => MarkupEdit::Remove,
        other => {
            return Err(format!(
                "action is assign, stroke, erase, clear, frame_hold, hold or remove, not {other}"
            ));
        }
    })
}

/// `markup_edit`: one Markup change, one undo step.
pub fn markup_edit(e: &mut Editor, args: &Map<String, Value>) -> Result<()> {
    crate::commands::check_keys(
        "markup_edit",
        args,
        &[
            "camera",
            "action",
            "frame",
            "resolution",
            "path",
            "stroke",
            "index",
            "on",
            "frames",
        ],
    )?;
    let id = match args.get("camera").and_then(Value::as_u64) {
        Some(id) => id,
        None => camera_id(e, args)?,
    };
    if e.scene.item(id).and_then(|i| i.camera.as_ref()).is_none() {
        return Err(format!("Item {id} is not a camera"));
    }
    let edit = edit_of(e, args)?;
    e.dispatch(Command::EditCamera {
        item: id,
        edit: CameraEdit::Markup(edit),
    })
}

/// `markup_save`: Save, one PNG per frame with a drawing.
pub fn markup_save(e: &Editor, args: &Map<String, Value>) -> Result<Value> {
    crate::commands::check_keys("markup_save", args, &["camera"])?;
    let id = camera_id(e, args)?;
    let files = markup(e, id)?.save()?;
    Ok(
        json!({"camera": id, "files": files.into_iter().map(|(f, p)| json!({"frame": f, "file": p})).collect::<Vec<_>>()}),
    )
}

/// The tools' definitions.
pub fn definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "markup_edit",
            "description": "Change a camera's Markup (drawings on its view, one per frame), one undo step. action: assign (resolution [w, h] px and path where Save writes, a #### run is the frame number), stroke (stroke {points [[x, y], ...] in the camera frame, 0..1 from the top left; color [r, g, b] 0..1, default red; size px, default 4; text: a text written from its one point, the top left of its first line, size px to the em, default 32, lines split at \\n} on frame), erase (index of a stroke on frame), clear (frame), frame_hold (on: a drawing shows on later frames until the next), hold (frames: how many frames a drawing shows without Frame Hold), remove. frame defaults to the current frame; camera to the camera with Markup.",
            "inputSchema": {"type": "object", "properties": {
                "camera": {"type": "integer"},
                "action": {"enum": ["assign", "stroke", "erase", "clear", "frame_hold", "hold", "remove"]},
                "frame": {"type": "integer"},
                "resolution": {"type": "array", "items": {"type": "integer"}, "minItems": 2, "maxItems": 2},
                "path": {"type": "string"},
                "stroke": {"type": "object"},
                "index": {"type": "integer"},
                "on": {"type": "boolean"},
                "frames": {"type": "integer"}
            }, "required": ["action"], "additionalProperties": false}
        }),
        json!({
            "name": "markup_get",
            "description": "Read a camera's Markup: what a person drew on its view to point at changes. Answers resolution, path, frame_hold, hold, the frames with drawings (stroke count and the file Save writes), and the strokes shown at frame (default the current frame; with Frame Hold or Hold an earlier drawing can show: shown_frame). With png, also writes that drawing as a transparent PNG there: render from the same camera at the same aspect and lay it over to see what it marks. camera defaults to the camera with Markup.",
            "inputSchema": {"type": "object", "properties": {
                "camera": {"type": "integer"},
                "frame": {"type": "integer"},
                "png": {"type": "string", "description": "Write the shown drawing to this PNG path."}
            }, "additionalProperties": false}
        }),
        json!({
            "name": "markup_save",
            "description": "Save a camera's Markup: one transparent PNG per frame with a drawing, at its resolution, named by its path. Answers the files.",
            "inputSchema": {"type": "object", "properties": {"camera": {"type": "integer"}}, "additionalProperties": false}
        }),
    ]
}
