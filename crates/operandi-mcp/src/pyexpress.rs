//! The `pyexpress_*` tools: write and test Python Expressions live
//! (operandi-core `rig_python.rs`), the rig modifier whose output a
//! Python script computes.
//!
//! - `pyexpress_list`: every Python Expression: its code, wiring, whether
//!   it is approved, and its last run (value, error, printed text).
//! - `pyexpress_set`: check the script, add a Python Expression or edit
//!   one, approve it for this computer and evaluate: one undo step;
//!   answers with the outcome.
use crate::bridge::{Bridge, Result};
use operandi_core::command_exec::{self, opt_bool};
use operandi_core::evaluate::Purpose;
use operandi_core::rig_python;
use operandi_core::{Editor, meshop_python};
use serde_json::{Map, Value, json};

/// The tools' definitions, for tools/list.
pub fn definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "pyexpress_list",
            "description": "Every Python Expression in the scene (rig modifiers whose output a Python script computes from wired inputs and the time): piece id, the channel it drives, its inputs, code, whether it is approved on this computer, and its last run (value, error with traceback, printed text). Also says whether this Operandi has Python.",
            "inputSchema": {"type": "object", "properties": {}, "additionalProperties": false},
        }),
        json!({
            "name": "pyexpress_set",
            "description": "Write a Python Expression and run it, as one undo step: check the script (errors refuse it unless force), add one (no piece) or edit piece, wire output item:channel and inputs name=item:channel,..., approve it for this computer (approve, default true) and evaluate at the current time. The script defines run(inputs) and returns the output's number (None leaves the channel); '# inputs: a, b' declares input ports; it also sees scene_time, frame, fps, remap(value, to_min, to_max, from_min, from_max, clamp, invert), and with a '# history:' / '# watch:' header (as for a Python Mesh Op) history, and state / state_reset to carry values between frames (springs, lag). Returns the outcome; play the timeline to see motion.",
            "inputSchema": {"type": "object", "properties": {
                "piece": {"type": "integer", "description": "The Python Expression to edit; omit to add one."},
                "code": {"type": "string"},
                "output": {"type": "string", "description": "The driven channel, item:channel (e.g. 5:rot.Z)."},
                "inputs": {"type": "string", "description": "name=item:channel, comma separated; name= unwires."},
                "approve": {"type": "boolean"},
                "force": {"type": "boolean", "description": "Write it even when the check finds errors."}
            }, "additionalProperties": false},
        }),
    ]
}

pub fn call(b: &mut Bridge, name: &str, args: &Map<String, Value>) -> Result<Value> {
    operandi_python::install_meshop_engine();
    match name {
        "pyexpress_list" => Ok(list(&b.editor)),
        "pyexpress_set" => set(b, args),
        _ => Err(format!("Unknown tool {name}")),
    }
}

fn describe(e: &Editor, p: &operandi_core::rig::Piece) -> Value {
    let inputs: Map<String, Value> = p
        .names
        .iter()
        .filter_map(|(k, v)| Some((k.strip_prefix("in.")?.to_owned(), json!(v))))
        .collect();
    json!({
        "piece": p.id,
        "item": p.item,
        "item_name": e.scene.item(p.item).map(|i| i.name.clone()),
        "output": rig_python::output(p).map(|k| format!("{}:{}", k.item, k.channel)),
        "inputs": inputs,
        "ports": rig_python::input_names(p),
        "code": rig_python::code(p),
        "approved": rig_python::approved(p),
        "enabled": p.flag("enable"),
        "last": rig_python::outcome_json(p.id),
    })
}

fn list(e: &Editor) -> Value {
    // Evaluate first, so `last` is this time's run.
    let _ = e.evaluated(Purpose::Final);
    let pieces: Vec<Value> = e
        .scene
        .animation
        .rig
        .pieces
        .iter()
        .filter(|p| p.kind == rig_python::KIND)
        .map(|p| describe(e, p))
        .collect();
    json!({"python": rig_python::check("").is_ok(), "pieces": pieces})
}

fn set(b: &mut Bridge, args: &Map<String, Value>) -> Result<Value> {
    let code = match args.get("code") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => return Err("code is text".into()),
    };
    let approve = opt_bool(args, "approve")?.unwrap_or(true);
    let force = opt_bool(args, "force")?.unwrap_or(false);
    let piece = args.get("piece").and_then(Value::as_u64);
    let mut issues = Vec::new();
    let mut checked = true;
    if let Some(code) = &code {
        match rig_python::check(code) {
            Ok(report) => issues = report.issues,
            Err(_) => checked = false,
        }
        let errors: Vec<String> = issues
            .iter()
            .filter(|i| i.is_error())
            .map(|i| match i.line {
                Some(l) => format!("line {l}: {}", i.message),
                None => i.message.clone(),
            })
            .collect();
        if !errors.is_empty() && !force {
            return Err(format!(
                "The script was not written: {}. Fix it, or pass force true.",
                errors.join("; ")
            ));
        }
    }
    let mut target = piece;
    b.staged(|e| {
        let mark = e.history_mark();
        let mut a = Map::new();
        for key in ["code", "output", "inputs"] {
            if let Some(v) = args.get(key).filter(|v| !v.is_null()) {
                a.insert(key.into(), v.clone());
            }
        }
        match piece {
            Some(id) => {
                a.insert("piece".into(), json!(id));
                command_exec::run(e, "operandi.rig.pythonSet", &a)?;
            }
            None => {
                command_exec::run(e, "operandi.rig.pythonAdd", &a)?;
                target = e.scene.animation.rig.pieces.last().map(|p| p.id);
            }
        }
        let id = target.ok_or("no Python Expression")?;
        if approve {
            let p = e
                .scene
                .animation
                .rig
                .piece(id)
                .ok_or("no Python Expression")?;
            let token = meshop_python::trust_token(rig_python::code(p));
            let a = json!({"piece": id, "trust": token});
            command_exec::run(
                e,
                "operandi.rig.pythonSet",
                a.as_object().expect("an object"),
            )?;
        }
        if e.steps_since(mark) > 1 {
            command_exec::fold_steps(e, mark, "Python Expression Code");
        }
        Ok(())
    })?;
    let id = target.expect("set when staged succeeded");
    let _ = b.editor.evaluated(Purpose::Final);
    let p = b
        .editor
        .scene
        .animation
        .rig
        .piece(id)
        .ok_or("no Python Expression")?;
    let mut out = describe(&b.editor, p);
    out["issues"] = json!(issues);
    out["checked"] = json!(checked);
    out["undo"] = json!(b.editor.history.undo.len());
    Ok(out)
}
