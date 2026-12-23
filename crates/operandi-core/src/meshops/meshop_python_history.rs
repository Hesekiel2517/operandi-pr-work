//! What a Python Mesh Op script sees of the scene at earlier times
//! (`history`), and what it needs to carry values from one frame to the
//! next (`state`): Operandi's own design for scripted secondary motion
//! (a muscle that jiggles after a keyed arm, a tail that lags).
//!
//! A script asks for history in its header, next to `# channels:`:
//!
//! ```text
//! # history: 1.0                   seconds back (default 0.5, 0 to 4)
//! # watch:
//! #   arm: item = "Arm"            an item, by name or by id
//! #   bend: channel = "Arm:rot.Z"  an item channel, item:channel
//! ```
//!
//! The scene is posed at every frame of the window through the shared
//! pose memo (pose_window.rs, which the Muscle jiggle uses too) and
//! measured in [`OpDef::scene_reads`](crate::meshop_types::OpDef), so the
//! op re-runs whenever a watched value changes at any time in the
//! window. The reads reach the run as numbers and go to the script as
//! JSON (`extra["history"]`).
//!
//! `state` is kept by the Python engine, per op, as a snapshot after each
//! frame (meshop_runtime.py). Core only tells it which op and frame this
//! is, the frame before, and a fingerprint of everything the state was
//! built from ([`state_extra`]); a changed fingerprint starts it over.
use crate::meshop_python::Issue;
use crate::meshop_types::OpContext;
use crate::{Mesh, Result, Scene};
use glam::DMat4;
use serde_json::{Value, json};

/// History length when a script watches something but gives none.
pub const DEFAULT_SECONDS: f64 = 0.5;
/// Longest history.
pub const MAX_SECONDS: f64 = 4.0;
/// Most frames in a window (4 s at 120 fps).
const MAX_FRAMES: f64 = 480.;
/// Most watched values.
const MAX_WATCH: usize = 32;

/// Where a watched value lives: an item by id or by name.
#[derive(Clone, Debug, PartialEq)]
pub enum ItemRef {
    Id(u64),
    Name(String),
}

/// What a watch line watches.
#[derive(Clone, Debug, PartialEq)]
pub enum Watched {
    /// An item's world matrix.
    Item(ItemRef),
    /// One of an item's channels (`pos.X`, `rot.Z`, a user channel ...).
    Channel(ItemRef, String),
}

/// One `name: item = ...` or `name: channel = ...` line.
#[derive(Clone, Debug, PartialEq)]
pub struct Watch {
    pub name: String,
    pub what: Watched,
    /// The script line it is on (1-based), for errors.
    pub line: u32,
}

/// A script's history header.
#[derive(Clone, Debug, PartialEq)]
pub struct HistorySpec {
    /// How far back, in seconds (0 to [`MAX_SECONDS`]).
    pub seconds: f64,
    pub watch: Vec<Watch>,
}

/// `body` (a comment's text after `#`, trimmed) as a header keyword
/// line: `channels:`, `watch:` or `history:` with an optional number.
/// A channel declaration such as `history: float = 1` is none of them.
pub(crate) fn keyword(body: &str) -> Option<&'static str> {
    let (word, rest) = body.split_once(':')?;
    let word = word.trim().to_ascii_lowercase();
    let rest = rest.trim();
    match word.as_str() {
        "channels" if rest.is_empty() => Some("channels"),
        "watch" if rest.is_empty() => Some("watch"),
        "history" if rest.is_empty() || rest.parse::<f64>().is_ok() => Some("history"),
        _ => None,
    }
}

/// The history header of `code`, or `None` when it has neither a
/// `# history:` nor a `# watch:` line. Lines that don't read come back as
/// warnings and are left out.
pub fn spec(code: &str) -> (Option<HistorySpec>, Vec<Issue>) {
    let mut issues = Vec::new();
    let mut seconds = None;
    let mut watch: Vec<Watch> = Vec::new();
    let mut found = false;
    let mut inside_watch = false;
    for (n, line) in code.lines().enumerate() {
        let line_no = n as u32 + 1;
        let t = line.trim();
        let Some(body) = t.strip_prefix('#') else {
            inside_watch = false;
            continue;
        };
        let indented = body.starts_with(char::is_whitespace);
        match keyword(body.trim()) {
            Some("history") => {
                found = true;
                inside_watch = false;
                let text = body.trim()["history:".len()..].trim();
                if seconds.is_some() {
                    issues.push(Issue::warning(Some(line_no), "history is given twice"));
                    continue;
                }
                let s = if text.is_empty() {
                    DEFAULT_SECONDS
                } else {
                    text.parse::<f64>().unwrap_or(DEFAULT_SECONDS)
                };
                let clamped = if s.is_finite() {
                    s.clamp(0., MAX_SECONDS)
                } else {
                    0.
                };
                if clamped != s {
                    issues.push(Issue::warning(
                        Some(line_no),
                        format!("history is 0 to {MAX_SECONDS} seconds; {s} counts as {clamped}"),
                    ));
                }
                seconds = Some(clamped);
                continue;
            }
            Some("watch") => {
                found = true;
                inside_watch = true;
                continue;
            }
            Some(_) => {
                inside_watch = false;
                continue;
            }
            None => {}
        }
        if !inside_watch {
            continue;
        }
        // A watch line is indented under the header; a bare comment ends it.
        if !indented || body.trim().is_empty() {
            inside_watch = false;
            continue;
        }
        match parse_watch(body.trim(), line_no) {
            Ok(w) if w.name == "self" => issues.push(Issue::warning(
                Some(line_no),
                "watch: “self” is this item, always in history.self; pick another name",
            )),
            Ok(w) if watch.iter().any(|o| o.name == w.name) => issues.push(Issue::warning(
                Some(line_no),
                format!("watch: “{}” is watched twice", w.name),
            )),
            Ok(_) if watch.len() >= MAX_WATCH => issues.push(Issue::warning(
                Some(line_no),
                format!("watch: at most {MAX_WATCH} values"),
            )),
            Ok(w) => watch.push(w),
            Err(e) => issues.push(Issue::warning(Some(line_no), format!("watch: {e}"))),
        }
    }
    if !found {
        return (None, issues);
    }
    let spec = HistorySpec {
        seconds: seconds.unwrap_or(DEFAULT_SECONDS),
        watch,
    };
    (Some(spec), issues)
}

fn parse_watch(text: &str, line: u32) -> Result<Watch> {
    let wrong = "write name: item = \"Item\" or name: channel = \"Item:pos.X\"";
    let (name, rest) = text.split_once(':').ok_or(wrong)?;
    let name = name.trim();
    crate::meshop_python::check_name(name)?;
    let (kind, value) = rest.split_once('=').ok_or(wrong)?;
    let value = value.trim();
    let unquoted = ['"', '\'']
        .iter()
        .find_map(|q| value.strip_prefix(*q).and_then(|v| v.strip_suffix(*q)));
    let item_ref = |text: &str| -> Result<ItemRef> {
        let text = text.trim();
        if text.is_empty() {
            return Err("name the item".into());
        }
        Ok(match text.parse::<u64>() {
            Ok(id) => ItemRef::Id(id),
            Err(_) => ItemRef::Name(text.into()),
        })
    };
    let what = match kind.trim().to_ascii_lowercase().as_str() {
        "item" => Watched::Item(match unquoted {
            Some(v) => ItemRef::Name(v.trim().into()),
            None => item_ref(value)?,
        }),
        "channel" => {
            let text = unquoted.unwrap_or(value);
            let (item, channel) = text
                .rsplit_once(':')
                .ok_or("a channel is \"Item:channel\", such as \"Arm:rot.Z\"")?;
            if channel.trim().is_empty() {
                return Err("name the channel after the colon".into());
            }
            Watched::Channel(item_ref(item)?, channel.trim().into())
        }
        other => return Err(format!("“{other}” isn't item or channel")),
    };
    Ok(Watch {
        name: name.into(),
        what,
        line,
    })
}

/// Whether a script with this code depends on the scene time: it reads
/// `scene_time` or `state`, or has a history header.
pub fn uses_time(code: &str) -> bool {
    code.contains("scene_time") || uses_state(code) || spec(code).0.is_some()
}

/// Whether a script keeps `state` between frames.
pub fn uses_state(code: &str) -> bool {
    code.contains("state")
}

// ---- the reads ----
//
// [item, frame ticks, fps, n, times (n), self matrices (16 n), then per
// watch line: a status and, when found, 16 n (item) or n (channel)
// numbers]. Empty when the script uses neither history nor state.

const HEAD: usize = 4;
const FOUND_ITEM: f64 = 1.;
const FOUND_CHANNEL: f64 = 2.;
const NO_ITEM: f64 = 0.;
const TWO_ITEMS: f64 = 3.;
const NO_CHANNEL: f64 = 4.;

/// The item `r` names in `scene`, or the status saying why there is none.
fn find(scene: &Scene, r: &ItemRef) -> std::result::Result<u64, f64> {
    match r {
        ItemRef::Id(id) => scene.item(*id).map(|i| i.id).ok_or(NO_ITEM),
        ItemRef::Name(name) => {
            let mut named = scene.items.iter().filter(|i| i.name == *name);
            match (named.next(), named.next()) {
                (Some(i), None) => Ok(i.id),
                (Some(_), Some(_)) => Err(TWO_ITEMS),
                _ => Err(NO_ITEM),
            }
        }
    }
}

fn world(scene: &Scene, item: u64) -> DMat4 {
    scene
        .world_matrix(item)
        .ok()
        .filter(|m| m.is_finite())
        .unwrap_or(DMat4::IDENTITY)
}

/// What the op measures for its history and state (`OpDef::scene_reads`).
pub fn scene_reads(code: &str, scene: &Scene, item: u64) -> Vec<f64> {
    let spec = spec(code).0;
    if spec.is_none() && !uses_state(code) {
        return Vec::new();
    }
    let rate = scene.time.rate;
    let fps = rate.as_f64();
    let valid = rate.is_valid() && fps.is_finite() && fps > 0.;
    let frame = if valid { rate.frame_duration().0 } else { 0 };
    let mut out = vec![item as f64, frame as f64, if valid { fps } else { 0. }, 0.];
    let Some(spec) = spec else {
        return out;
    };
    // The window: `steps` frames back, then now.
    let current = scene.time.current;
    let steps = if valid {
        (spec.seconds * fps - 1e-9).ceil().clamp(0., MAX_FRAMES) as i64
    } else {
        0
    };
    let earlier =
        crate::anim::pose_window::times_before(current, crate::time_tick::Tick(frame), steps);
    let (doc, shared) = crate::anim::pose_window::document(scene);
    let posed: Vec<std::sync::Arc<Scene>> = if crate::anim::pose_window::animated(doc) {
        let generation = crate::anim::pose_window::generation(doc, shared);
        crate::anim::pose_window::poses(doc, &earlier, generation)
    } else {
        Vec::new()
    };
    // Every time's scene, oldest first: the poses, or (nothing animated)
    // the scene itself; now is always the scene being evaluated.
    let scenes: Vec<&Scene> = if posed.len() == earlier.len() {
        posed
            .iter()
            .map(|s| &**s)
            .chain(std::iter::once(scene))
            .collect()
    } else {
        vec![scene; earlier.len() + 1]
    };
    out[3] = scenes.len() as f64;
    out.extend(
        earlier
            .iter()
            .chain(std::iter::once(&current))
            .map(|t| t.seconds()),
    );
    for s in &scenes {
        out.extend(world(s, item).to_cols_array());
    }
    for w in &spec.watch {
        match &w.what {
            Watched::Item(r) => match find(scene, r) {
                Ok(id) => {
                    out.push(FOUND_ITEM);
                    for s in &scenes {
                        out.extend(world(s, id).to_cols_array());
                    }
                }
                Err(status) => out.push(status),
            },
            Watched::Channel(r, channel) => match find(scene, r) {
                Ok(id) => {
                    let key = crate::animation::ChannelKey::new(id, channel);
                    let values: Option<Vec<f64>> = scenes
                        .iter()
                        .map(|s| crate::animation::read(s, &key).filter(|v| v.is_finite()))
                        .collect();
                    match values {
                        Some(v) => {
                            out.push(FOUND_CHANNEL);
                            out.extend(v);
                        }
                        None => out.push(NO_CHANNEL),
                    }
                }
                Err(status) => out.push(status),
            },
        }
    }
    out
}

/// The `history` the script gets, from the reads, as JSON; `Null` without
/// a header. A watch line whose item or channel isn't there is an error
/// naming the line.
pub fn history_json(code: &str, reads: &[f64]) -> Result<Value> {
    let Some(spec) = spec(code).0 else {
        return Ok(Value::Null);
    };
    let bad = || "the scene reads for history are incomplete".to_string();
    if reads.len() < HEAD {
        return Err(bad());
    }
    let fps = reads[2];
    let n = reads[3] as usize;
    let mut at = HEAD;
    let mut take = |count: usize| -> Result<&[f64]> {
        let s = reads.get(at..at + count).ok_or_else(bad)?;
        at += count;
        Ok(s)
    };
    let times = take(n)?.to_vec();
    let matrices = |flat: &[f64]| -> Vec<Value> { flat.chunks(16).map(|m| json!(m)).collect() };
    let own = matrices(take(16 * n)?);
    let mut watched = serde_json::Map::new();
    for w in &spec.watch {
        let status = take(1)?[0];
        let what = || match &w.what {
            Watched::Item(ItemRef::Id(id)) | Watched::Channel(ItemRef::Id(id), _) => {
                format!("item {id}")
            }
            Watched::Item(ItemRef::Name(name)) | Watched::Channel(ItemRef::Name(name), _) => {
                format!("an item named “{name}”")
            }
        };
        let fail = |why: String| format!("line {}: watch “{}”: {why}", w.line, w.name);
        let entry = if status == FOUND_ITEM {
            json!({"kind": "item", "matrices": matrices(take(16 * n)?)})
        } else if status == FOUND_CHANNEL {
            json!({"kind": "channel", "values": take(n)?})
        } else if status == TWO_ITEMS {
            return Err(fail(format!(
                "there is more than one item named that; watch it by its id ({})",
                what()
            )));
        } else if status == NO_CHANNEL {
            let channel = match &w.what {
                Watched::Channel(_, c) => c.as_str(),
                Watched::Item(_) => "",
            };
            return Err(fail(format!("{} has no channel “{channel}”", what())));
        } else {
            return Err(fail(format!("the scene has no {}", what())));
        };
        watched.insert(w.name.clone(), entry);
    }
    Ok(json!({
        "seconds": spec.seconds,
        "fps": fps,
        "times": times,
        "self": own,
        "watch": watched,
    }))
}

/// What the engine needs to keep `state` for this run, as JSON; `Null`
/// when the script doesn't use it. `key` names the op (item and op id),
/// `frame` and `prev` are this frame's tick and the one before, and
/// `fingerprint` changes whenever the state would be built differently:
/// the code, the channel values, the history header and the input's
/// topology (counts and polygons, not point positions).
pub fn state_extra(ctx: &OpContext, code: &str, channels: &Value) -> Value {
    if !uses_state(code) {
        return Value::Null;
    }
    let item = ctx.reads.first().copied().unwrap_or(0.) as u64;
    let frame_ticks = ctx.reads.get(1).copied().unwrap_or(0.) as i64;
    let now = ctx.time.0;
    json!({
        "key": format!("{item}:{}", ctx.op),
        "frame": now,
        "prev": now.saturating_sub(frame_ticks.max(1)),
        "fingerprint": format!("{:016x}", fingerprint(code, channels, ctx.input)),
    })
}

fn fingerprint(code: &str, channels: &Value, input: &Mesh) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    code.hash(&mut h);
    channels.to_string().hash(&mut h);
    input.vertices.len().hash(&mut h);
    input.faces.len().hash(&mut h);
    for f in input.faces.iter() {
        f.vertices.hash(&mut h);
    }
    h.finish()
}
