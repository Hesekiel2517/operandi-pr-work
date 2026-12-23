//! Argument readers and small helpers the shot commands share.
use super::shot_list::{MAX_FRAMES, MAX_TEXT};
use crate::{Editor, Result, Scene};
use serde_json::{Map, Value};

pub type Args = Map<String, Value>;

/// Text of `k`, if given (numbers and booleans as written).
pub fn opt_text(a: &Args, k: &str) -> Option<String> {
    match a.get(k)? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

pub fn req_text(a: &Args, k: &str) -> Result<String> {
    opt_text(a, k).ok_or_else(|| format!("{k} is required"))
}

/// A code, name, status or template: trimmed, not too long.
pub fn short_text(a: &Args, k: &str) -> Result<Option<String>> {
    let Some(t) = opt_text(a, k) else {
        return Ok(None);
    };
    let t = t.trim().to_owned();
    if t.len() > MAX_TEXT {
        return Err(format!("{k} is longer than {MAX_TEXT} bytes"));
    }
    Ok(Some(t))
}

pub fn opt_bool(a: &Args, k: &str) -> Result<Option<bool>> {
    match a.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(b)) => Ok(Some(*b)),
        Some(Value::Number(n)) => Ok(Some(n.as_f64().unwrap_or(0.) != 0.)),
        Some(Value::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "on" | "yes" => Ok(Some(true)),
            "0" | "false" | "off" | "no" => Ok(Some(false)),
            _ => Err(format!("{k} is true or false")),
        },
        Some(_) => Err(format!("{k} is true or false")),
    }
}

/// `frames:"1-120"` (or `"7"` for one frame, `""`/`none` to clear):
/// `Some(None)` clears.
pub fn frames_arg(a: &Args, k: &str) -> Result<Option<Option<(i64, i64)>>> {
    let Some(t) = opt_text(a, k) else {
        return Ok(None);
    };
    parse_frames(&t).map(Some)
}

pub fn parse_frames(t: &str) -> Result<Option<(i64, i64)>> {
    let t = t.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    let bad = || format!("Frames are first-last (1-120) or one frame, not \"{t}\"");
    // A leading minus is a negative first frame, not the separator.
    let split = t[1..].find(['-', ':']).map(|i| i + 1);
    let (a, b) = match split {
        Some(i) => (&t[..i], &t[i + 1..]),
        None => (t, t),
    };
    let a: i64 = a.trim().parse().map_err(|_| bad())?;
    let b: i64 = b.trim().parse().map_err(|_| bad())?;
    if b < a {
        return Err(format!("{t}: the last frame is before the first"));
    }
    if b.saturating_sub(a) > MAX_FRAMES {
        return Err(format!("{t} is too long"));
    }
    Ok(Some((a, b)))
}

pub fn frames_text(f: Option<(i64, i64)>) -> String {
    match f {
        None => String::new(),
        Some((a, b)) if a == b => a.to_string(),
        Some((a, b)) => format!("{a}-{b}"),
    }
}

/// `shot:` as an id or code; else the selected row.
pub fn shot_arg(scene: &Scene, a: &Args) -> Result<u64> {
    match opt_text(a, "shot") {
        Some(t) => find_shot(scene, &t).ok_or_else(|| format!("No shot {t}")),
        None => scene
            .shots
            .current
            .filter(|id| scene.shots.shot(*id).is_some())
            .ok_or_else(|| "No shot selected (give shot:)".into()),
    }
}

/// A shot by id or code.
pub fn find_shot(scene: &Scene, t: &str) -> Option<u64> {
    let t = t.trim();
    let all = &scene.shots.shots;
    if let Ok(id) = t.parse::<u64>()
        && all.iter().any(|s| s.id == id)
    {
        return Some(id);
    }
    all.iter().find(|s| s.code == t).map(|s| s.id)
}

/// `group:` as a pass group id or name.
pub fn group_arg(scene: &Scene, a: &Args) -> Result<u64> {
    let t = req_text(a, "group")?;
    let t = t.trim();
    scene
        .render_passes
        .groups
        .iter()
        .find(|g| g.id.to_string() == t || g.name == t)
        .map(|g| g.id)
        .ok_or_else(|| format!("No pass group {t}"))
}

/// A pass of group `g` by id or name.
pub fn find_pass(scene: &Scene, g: u64, t: &str) -> Option<u64> {
    let t = t.trim();
    let grp = scene.pass_group(g)?;
    grp.passes
        .iter()
        .find(|p| p.id.to_string() == t || p.name == t)
        .map(|p| p.id)
}

/// A camera item from `camera:` (id or name; empty clears).
pub fn camera_arg(scene: &Scene, a: &Args) -> Result<Option<Option<u64>>> {
    let Some(t) = opt_text(a, "camera") else {
        return Ok(None);
    };
    find_camera(scene, &t).map(Some)
}

/// A camera by id or name; empty or `none` is `None`.
pub fn find_camera(scene: &Scene, t: &str) -> Result<Option<u64>> {
    let t = t.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    scene
        .items
        .iter()
        .filter(|i| i.camera.is_some())
        .find(|i| i.id.to_string() == t || i.name == t)
        .map(|i| Some(i.id))
        .ok_or_else(|| format!("No camera {t}"))
}

/// A fresh id from the scene's counter (ids are never reused).
pub fn new_id(s: &mut Scene) -> Result<u64> {
    if s.next_id >= u64::MAX - 1 {
        return Err("Scene item/identity budget exhausted".into());
    }
    let id = s.next_id;
    s.next_id += 1;
    Ok(id)
}

/// A plain undo step: `edit` changes the scene; nothing is recorded when
/// it leaves the scene as it was, and an error leaves it untouched.
pub fn step(
    e: &mut Editor,
    label: &str,
    edit: impl FnOnce(&mut Scene) -> Result<()>,
) -> Result<()> {
    let before = e.scene.clone();
    if let Err(err) = edit(&mut e.scene) {
        e.scene = before;
        return Err(err);
    }
    if e.scene != before {
        e.record(label.into(), before);
    }
    Ok(())
}
