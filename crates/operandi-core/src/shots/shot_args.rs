//! Argument readers and small helpers the shot commands share.
use super::shot_activate::{locate, shot};
use super::shot_list::{MAX_TEXT, Strip};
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

/// A name, code or status: trimmed, not too long.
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

pub fn opt_f64(a: &Args, k: &str) -> Result<Option<f64>> {
    match a.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => Ok(n.as_f64()),
        Some(Value::String(s)) => s
            .trim()
            .replace(',', ".")
            .parse::<f64>()
            .map(Some)
            .map_err(|_| format!("{k} is a number")),
        Some(_) => Err(format!("{k} is a number")),
    }
    .and_then(|v| match v {
        Some(x) if !x.is_finite() => Err(format!("{k} is a finite number")),
        v => Ok(v),
    })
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
    if (b - a) as f64 > super::shot_list::MAX_FRAMES {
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
            .filter(|id| locate(scene, *id).is_some())
            .ok_or_else(|| "No shot selected (give shot:)".into()),
    }
}

pub fn find_shot(scene: &Scene, t: &str) -> Option<u64> {
    let t = t.trim();
    let all = || scene.shots.sequences.iter().flat_map(|q| q.shots.iter());
    if let Ok(id) = t.parse::<u64>()
        && all().any(|s| s.id == id)
    {
        return Some(id);
    }
    all().find(|s| s.code == t).map(|s| s.id)
}

/// `sequence:` as an id or name; else the selected shot's, else the
/// first.
pub fn seq_arg(scene: &Scene, a: &Args) -> Result<u64> {
    let seqs = &scene.shots.sequences;
    match opt_text(a, "sequence") {
        Some(t) => {
            let t = t.trim();
            seqs.iter()
                .find(|q| q.id.to_string() == t || q.name == t)
                .map(|q| q.id)
                .ok_or_else(|| format!("No sequence {t}"))
        }
        None => scene
            .shots
            .current
            .and_then(|id| locate(scene, id))
            .map(|(q, _)| seqs[q].id)
            .or_else(|| seqs.first().map(|q| q.id))
            .ok_or_else(|| "There is no sequence yet".into()),
    }
}

/// `take:` as an id or name in the shot; else its active take.
pub fn take_arg(scene: &Scene, a: &Args, shot_id: u64) -> Result<u64> {
    let sh = shot(scene, shot_id).ok_or("shot gone")?;
    match opt_text(a, "take") {
        Some(t) => {
            let t = t.trim();
            sh.takes
                .iter()
                .find(|k| k.id.to_string() == t || k.name == t)
                .map(|k| k.id)
                .ok_or_else(|| format!("Shot {} has no take {t}", sh.code))
        }
        None => Ok(sh.current_take().map_or(sh.active_take, |t| t.id)),
    }
}

/// `clip:` as an id or name.
pub fn clip_arg(scene: &Scene, a: &Args) -> Result<u64> {
    let t = req_text(a, "clip")?;
    let t = t.trim();
    scene
        .shots
        .clips
        .iter()
        .find(|c| c.id.to_string() == t || c.name == t)
        .map(|c| c.id)
        .ok_or_else(|| format!("No clip {t}"))
}

/// Where strip `id` lives: (shot, take).
pub fn strip_home(scene: &Scene, id: u64) -> Option<(u64, u64)> {
    scene.shots.sequences.iter().find_map(|q| {
        q.shots.iter().find_map(|s| {
            s.takes
                .iter()
                .find(|t| t.strips.iter().any(|x| x.id == id))
                .map(|t| (s.id, t.id))
        })
    })
}

pub fn strip_arg(scene: &Scene, a: &Args) -> Result<(u64, u64, u64)> {
    let id: u64 = req_text(a, "strip")?
        .trim()
        .parse()
        .map_err(|_| "strip is an id")?;
    let (s, t) = strip_home(scene, id).ok_or_else(|| format!("No strip {id}"))?;
    Ok((s, t, id))
}

pub fn strip_mut(scene: &mut Scene, id: u64) -> Result<&mut Strip> {
    let (s, t) = strip_home(scene, id).ok_or_else(|| format!("No strip {id}"))?;
    let sh = super::shot_activate::shot_mut(scene, s)?;
    sh.take_mut(t)
        .and_then(|t| t.strips.iter_mut().find(|x| x.id == id))
        .ok_or_else(|| format!("No strip {id}"))
}

/// A camera item from `camera:` (id or name; empty clears).
pub fn camera_arg(scene: &Scene, a: &Args) -> Result<Option<Option<u64>>> {
    let Some(t) = opt_text(a, "camera") else {
        return Ok(None);
    };
    let t = t.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("none") {
        return Ok(Some(None));
    }
    scene
        .items
        .iter()
        .filter(|i| i.camera.is_some())
        .find(|i| i.id.to_string() == t || i.name == t)
        .map(|i| Some(Some(i.id)))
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

/// A plain undo step: `edit` changes the scene; if a shot is active its
/// stack is compiled again in the same step.
pub fn step(
    e: &mut Editor,
    label: &str,
    edit: impl FnOnce(&mut Scene) -> Result<()>,
) -> Result<()> {
    let before = e.scene.clone();
    let run = edit(&mut e.scene).and_then(|()| {
        if e.scene.shots != before.shots {
            super::shot_activate::recompile(&mut e.scene)
        } else {
            Ok(())
        }
    });
    if let Err(err) = run {
        e.scene = before;
        return Err(err);
    }
    if e.scene != before {
        e.record(label.into(), before);
    }
    Ok(())
}

/// A free name from `base` among `taken`.
pub fn free_name(base: &str, taken: impl Fn(&str) -> bool) -> String {
    crate::user_defaults::free_name(base, taken)
}
