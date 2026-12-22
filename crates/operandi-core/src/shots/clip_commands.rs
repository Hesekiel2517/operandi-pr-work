//! The `operandi.clip.*` and `operandi.strip.*` commands, and tweak mode.
use super::clip_stack;
use super::shot_activate::{self, shot, shot_mut};
use super::shot_args::*;
use super::shot_list::{BlendMode, Clip, ClipChannel, Extrapolation, MAX_CLIPS, MAX_ROWS, Strip};
use crate::animation::ChannelKey;
use crate::{Editor, Result, Scene};
use serde_json::Value;
use std::collections::BTreeMap;

/// Returns whether `name` was a clip or strip command.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<bool> {
    Ok(clip_commands(e, name, a)? || strip_commands(e, name, a)?)
}

fn clip_commands(e: &mut Editor, name: &str, a: &Args) -> Result<bool> {
    match name {
        "operandi.clip.capture" => {
            let items = item_list(&e.scene, a)?;
            let nm = short_text(a, "name")?.unwrap_or_default();
            let keep = opt_bool(a, "keep")?.unwrap_or(false);
            let strip = opt_bool(a, "strip")?.unwrap_or(true);
            step(e, "Capture Clip", |s| capture(s, &items, &nm, keep, strip))?;
        }
        "operandi.clip.bake" => {
            let nm = short_text(a, "name")?.unwrap_or_default();
            step(e, "Bake Clip", |s| bake(s, &nm))?;
        }
        "operandi.clip.rename" => {
            let id = clip_arg(&e.scene, a)?;
            let nm = short_text(a, "name")?
                .filter(|n| !n.is_empty())
                .ok_or("name is required")?;
            step(e, "Rename Clip", |s| {
                clip_mut(s, id)?.name = nm;
                Ok(())
            })?;
        }
        "operandi.clip.duplicate" => {
            let id = clip_arg(&e.scene, a)?;
            step(e, "Duplicate Clip", |s| {
                let mut c = s
                    .shots
                    .clips
                    .iter()
                    .find(|c| c.id == id)
                    .cloned()
                    .ok_or("clip gone")?;
                c.id = new_id(s)?;
                c.name = free_name(&c.name, |n| s.shots.clips.iter().any(|x| x.name == n));
                s.shots.clips.push(c);
                Ok(())
            })?;
        }
        "operandi.clip.delete" => {
            let id = clip_arg(&e.scene, a)?;
            if active_uses(&e.scene, id) {
                shot_activate::leave(e)?;
            }
            step(e, "Delete Clip", |s| {
                s.shots.clips.retain(|c| c.id != id);
                for q in &mut s.shots.sequences {
                    for sh in &mut q.shots {
                        for t in &mut sh.takes {
                            t.strips.retain(|x| x.clip != id);
                        }
                    }
                }
                Ok(())
            })?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn active_uses(scene: &Scene, clip: u64) -> bool {
    let Some(a) = &scene.shots.active else {
        return false;
    };
    shot(scene, a.shot)
        .and_then(|s| s.take(a.take))
        .is_some_and(|t| t.strips.iter().any(|x| x.clip == clip))
}

fn clip_mut(s: &mut Scene, id: u64) -> Result<&mut Clip> {
    s.shots
        .clips
        .iter_mut()
        .find(|c| c.id == id)
        .ok_or_else(|| format!("No clip {id}"))
}

/// `items:` ids or names; else the selected items; else every animated
/// item.
fn item_list(scene: &Scene, a: &Args) -> Result<Vec<u64>> {
    let find = |t: &str| -> Result<u64> {
        let t = t.trim();
        scene
            .items
            .iter()
            .find(|i| i.id.to_string() == t || i.name == t)
            .map(|i| i.id)
            .ok_or_else(|| format!("No item {t}"))
    };
    match a.get("items") {
        Some(Value::Array(v)) => v
            .iter()
            .map(|x| match x {
                Value::String(t) => find(t),
                Value::Number(n) => find(&n.to_string()),
                _ => Err("items are item ids or names".into()),
            })
            .collect(),
        Some(Value::String(t)) => t
            .split(',')
            .filter(|x| !x.trim().is_empty())
            .map(find)
            .collect(),
        Some(Value::Number(n)) => Ok(vec![find(&n.to_string())?]),
        _ => {
            let sel = scene.selected_items();
            if !sel.is_empty() {
                return Ok(sel);
            }
            let mut all: Vec<u64> = scene.animation.channels.keys().map(|k| k.item).collect();
            all.dedup();
            Ok(all)
        }
    }
}

/// Moves (or copies, `keep`) the scene's keys on `items` into a new clip;
/// with `strip` the selected shot's active take plays it where its keys
/// are. Channels the active shot already writes are left out.
fn capture(s: &mut Scene, items: &[u64], name: &str, keep: bool, strip: bool) -> Result<()> {
    if s.shots.clips.len() >= MAX_CLIPS {
        return Err("Too many clips".into());
    }
    let compiled: Vec<ChannelKey> = s
        .shots
        .active
        .as_ref()
        .map(|a| a.base.iter().map(|b| b.key.clone()).collect())
        .unwrap_or_default();
    let take: Vec<ClipChannel> = s
        .animation
        .channels
        .iter()
        .filter(|(k, c)| items.contains(&k.item) && !c.curve.is_empty() && !compiled.contains(k))
        .map(|(k, c)| ClipChannel {
            key: k.clone(),
            channel: c.clone(),
        })
        .collect();
    if take.is_empty() {
        return Err("Nothing to capture: those items have no keys of their own".into());
    }
    let base = if name.is_empty() { "Clip" } else { name };
    let name = free_name(base, |n| s.shots.clips.iter().any(|c| c.name == n));
    let id = new_id(s)?;
    let clip = Clip {
        id,
        name,
        channels: take,
    };
    let extent = clip.extent(s.time.rate).unwrap_or((0., 0.));
    if !keep {
        for c in &clip.channels {
            s.animation.channels.remove(&c.key);
        }
    }
    s.shots.clips.push(clip);
    if strip {
        let shot_id = s.shots.active.as_ref().map(|a| a.shot).or(s.shots.current);
        if let Some(sid) = shot_id.filter(|x| shot(s, *x).is_some()) {
            let sid_take = shot(s, sid)
                .and_then(|x| x.current_take())
                .map(|t| t.id)
                .ok_or("shot has no take")?;
            add_strip(s, sid, sid_take, id, extent.0, None)?;
        }
    }
    crate::animation::repose(s);
    Ok(())
}

/// The active shot's result (every channel its stack writes) as a new
/// clip, for export or as a fresh start.
fn bake(s: &mut Scene, name: &str) -> Result<()> {
    let a = s.shots.active.as_ref().ok_or("Enter a shot first")?;
    let channels: Vec<ClipChannel> = a
        .compiled
        .iter()
        .filter_map(|c| {
            s.animation.channels.get(&c.key).map(|ch| ClipChannel {
                key: c.key.clone(),
                channel: ch.clone(),
            })
        })
        .collect();
    if channels.is_empty() {
        return Err("The shot plays no clip".into());
    }
    let base = if name.is_empty() { "Baked" } else { name };
    let name = free_name(base, |n| s.shots.clips.iter().any(|c| c.name == n));
    let id = new_id(s)?;
    s.shots.clips.push(Clip { id, name, channels });
    Ok(())
}

pub(crate) fn add_strip(
    s: &mut Scene,
    shot_id: u64,
    take: u64,
    clip: u64,
    start: f64,
    track: Option<u32>,
) -> Result<u64> {
    let rate = s.time.rate;
    let c = s
        .shots
        .clips
        .iter()
        .find(|c| c.id == clip)
        .ok_or("clip gone")?;
    let (a, b) = c.extent(rate).unwrap_or((0., 0.));
    let id = new_id(s)?;
    let t = shot_mut(s, shot_id)?.take_mut(take).ok_or("take gone")?;
    if t.strips.len() >= MAX_ROWS {
        return Err("Too many strips".into());
    }
    let mut strip = Strip::new(id, clip, start, (a, b.max(a)));
    strip.track = track.unwrap_or_else(|| t.strips.iter().map(|x| x.track + 1).max().unwrap_or(0));
    t.strips.push(strip);
    Ok(id)
}

fn strip_commands(e: &mut Editor, name: &str, a: &Args) -> Result<bool> {
    match name {
        "operandi.strip.add" => {
            let sid = shot_arg(&e.scene, a)?;
            let take = take_arg(&e.scene, a, sid)?;
            let clip = clip_arg(&e.scene, a)?;
            let start = opt_f64(a, "start")?;
            let track = opt_f64(a, "track")?.map(|v| v.max(0.) as u32);
            step(e, "Add Strip", |s| {
                let start = start.unwrap_or_else(|| {
                    crate::animation::frames(s.time.rate, s.time.current).round()
                });
                add_strip(s, sid, take, clip, start, track).map(|_| ())
            })?;
        }
        "operandi.strip.set" => {
            let (_, _, id) = strip_arg(&e.scene, a)?;
            let edit = StripEdit::read(a)?;
            step(e, "Edit Strip", |s| {
                let st = strip_mut(s, id)?;
                edit.apply(st)?;
                Ok(())
            })?;
        }
        "operandi.strip.delete" => {
            let (sid, take, id) = strip_arg(&e.scene, a)?;
            step(e, "Delete Strip", |s| {
                let t = shot_mut(s, sid)?.take_mut(take).ok_or("take gone")?;
                t.strips.retain(|x| x.id != id);
                if let Some(act) = &mut s.shots.active
                    && act.tweak == Some(id)
                {
                    act.tweak = None;
                }
                Ok(())
            })?;
        }
        "operandi.strip.split" => {
            let (sid, take, id) = strip_arg(&e.scene, a)?;
            let at = opt_f64(a, "frame")?;
            step(e, "Split Strip", |s| {
                let at =
                    at.unwrap_or_else(|| crate::animation::frames(s.time.rate, s.time.current));
                split(s, sid, take, id, at)
            })?;
        }
        "operandi.shot.tweak" => {
            let (sid, take, id) = strip_arg(&e.scene, a)?;
            let inside = e
                .scene
                .shots
                .active
                .as_ref()
                .is_some_and(|x| x.shot == sid && x.take == take);
            if !inside {
                shot_activate::enter(e, sid, Some(take), &[])?;
            }
            step(e, "Tweak Strip", |s| {
                s.shots.active.as_mut().ok_or("shot not active")?.tweak = Some(id);
                Ok(())
            })?;
        }
        "operandi.shot.tweakDone" => {
            step(e, "Done Tweaking", |s| {
                if let Some(act) = &mut s.shots.active {
                    act.tweak = None;
                }
                Ok(())
            })?;
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// Splits strip `id` at scene frame `at` into two strips that play
/// exactly what it played (lossless while speed is constant).
fn split(s: &mut Scene, sid: u64, take: u64, id: u64, at: f64) -> Result<()> {
    let new = new_id(s)?;
    let t = shot_mut(s, sid)?.take_mut(take).ok_or("take gone")?;
    let i = t
        .strips
        .iter()
        .position(|x| x.id == id)
        .ok_or("strip gone")?;
    let st = &t.strips[i];
    if at <= st.start + 1e-6 || at >= st.end() - 1e-6 {
        return Err("Split inside the strip".into());
    }
    if !st.time_map.is_empty() || st.extrapolation.loops() {
        return Err("Strips with a time map or a loop can't be split yet".into());
    }
    let (cut, _) = clip_stack::local_frame(st, at).ok_or("Split inside the strip")?;
    let mut right = st.clone();
    right.id = new;
    right.start = at;
    if st.src_out < st.src_in {
        return Err("Strips that play their range backwards can't be split yet".into());
    }
    let mut left = st.clone();
    if st.reverse != (st.speed < 0.) {
        // Backwards: the left part plays the clip's later frames.
        left.src_in = cut;
        right.src_out = cut;
    } else {
        left.src_out = cut;
        right.src_in = cut;
    }
    left.blend_out = 0.;
    right.blend_in = 0.;
    t.strips[i] = left;
    t.strips.insert(i + 1, right);
    Ok(())
}

/// The strip fields `operandi.strip.set` may change.
#[derive(Default)]
struct StripEdit {
    start: Option<f64>,
    src_in: Option<f64>,
    src_out: Option<f64>,
    speed: Option<f64>,
    length: Option<Option<f64>>,
    track: Option<u32>,
    reverse: Option<bool>,
    mute: Option<bool>,
    mode: Option<BlendMode>,
    extrapolation: Option<Extrapolation>,
    weight: Option<f64>,
    blend_in: Option<f64>,
    blend_out: Option<f64>,
    mask: Option<Vec<String>>,
    ramp: Option<Vec<(f64, f64)>>,
    time_map: Option<Vec<(f64, f64)>>,
    bind: Option<BTreeMap<u64, u64>>,
}

impl StripEdit {
    fn read(a: &Args) -> Result<StripEdit> {
        let word = |k: &str| opt_text(a, k).map(|t| t.trim().to_owned());
        let mode =
            match word("mode") {
                Some(w) => Some(BlendMode::parse(&w).ok_or_else(|| {
                    format!("mode is replace, add, multiply or subtract, not {w}")
                })?),
                None => None,
            };
        let extrapolation = match word("extrapolation") {
            Some(w) => Some(Extrapolation::parse(&w).ok_or_else(|| {
                format!("extrapolation is none, hold, loop or loopOffset, not {w}")
            })?),
            None => None,
        };
        let length = match word("length") {
            None => None,
            Some(w) if w.is_empty() || w == "none" => Some(None),
            Some(_) => Some(opt_f64(a, "length")?),
        };
        Ok(StripEdit {
            start: opt_f64(a, "start")?,
            src_in: opt_f64(a, "in")?,
            src_out: opt_f64(a, "out")?,
            speed: opt_f64(a, "speed")?,
            length,
            track: opt_f64(a, "track")?.map(|v| v.clamp(0., 1000.) as u32),
            reverse: opt_bool(a, "reverse")?,
            mute: opt_bool(a, "mute")?,
            mode,
            extrapolation,
            weight: opt_f64(a, "weight")?,
            blend_in: opt_f64(a, "blendIn")?,
            blend_out: opt_f64(a, "blendOut")?,
            mask: word("mask").map(|m| {
                m.split(',')
                    .map(|x| x.trim().to_owned())
                    .filter(|x| !x.is_empty())
                    .collect()
            }),
            ramp: word("ramp").map(|t| pairs(&t)).transpose()?,
            time_map: word("timeMap").map(|t| pairs(&t)).transpose()?,
            bind: word("bind").map(|t| binds(&t)).transpose()?,
        })
    }

    fn apply(self, st: &mut Strip) -> Result<()> {
        let set = |dst: &mut f64, v: Option<f64>| {
            if let Some(v) = v {
                *dst = v;
            }
        };
        set(&mut st.start, self.start);
        set(&mut st.src_in, self.src_in);
        set(&mut st.src_out, self.src_out);
        set(&mut st.speed, self.speed);
        set(&mut st.weight, self.weight.map(|w| w.clamp(0., 1.)));
        set(&mut st.blend_in, self.blend_in.map(|v| v.max(0.)));
        set(&mut st.blend_out, self.blend_out.map(|v| v.max(0.)));
        if let Some(v) = self.length {
            st.length = v.filter(|l| *l > 0.);
        }
        if let Some(v) = self.track {
            st.track = v;
        }
        if let Some(v) = self.reverse {
            st.reverse = v;
        }
        if let Some(v) = self.mute {
            st.mute = v;
        }
        if let Some(v) = self.mode {
            st.mode = v;
        }
        if let Some(v) = self.extrapolation {
            st.extrapolation = v;
        }
        if let Some(v) = self.mask {
            st.mask = v;
        }
        if let Some(v) = self.ramp {
            st.ramp = v.into_iter().map(|(x, w)| (x, w.clamp(0., 1.))).collect();
        }
        if let Some(v) = self.time_map {
            st.time_map = v;
        }
        if let Some(v) = self.bind {
            st.bind = v;
        }
        if st.speed == 0. || !st.speed.is_finite() {
            return Err("speed can't be 0".into());
        }
        if (st.end() - st.start).abs() > super::shot_list::MAX_FRAMES {
            return Err("The strip is too long".into());
        }
        Ok(())
    }
}

/// `"0:0, 10:1"` → [(0,0), (10,1)], sorted by the first number.
fn pairs(t: &str) -> Result<Vec<(f64, f64)>> {
    let mut v = Vec::new();
    for part in t.split([',', ';']).map(str::trim).filter(|p| !p.is_empty()) {
        let (x, y) = part
            .split_once(':')
            .ok_or_else(|| format!("{part}: write frame:value pairs, like 0:0, 10:1"))?;
        let x: f64 = x
            .trim()
            .parse()
            .map_err(|_| format!("{part} is not a number pair"))?;
        let y: f64 = y
            .trim()
            .parse()
            .map_err(|_| format!("{part} is not a number pair"))?;
        if !x.is_finite() || !y.is_finite() {
            return Err(format!("{part} is not a number pair"));
        }
        v.push((x, y));
    }
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(v)
}

/// `"3>7, 4>8"`: the clip's item 3 moves item 7 instead.
fn binds(t: &str) -> Result<BTreeMap<u64, u64>> {
    let mut m = BTreeMap::new();
    for part in t.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (a, b) = part
            .split_once('>')
            .ok_or_else(|| format!("{part}: write clipItem>sceneItem, like 3>7"))?;
        let a: u64 = a
            .trim()
            .parse()
            .map_err(|_| format!("{part}: item ids are numbers"))?;
        let b: u64 = b
            .trim()
            .parse()
            .map_err(|_| format!("{part}: item ids are numbers"))?;
        m.insert(a, b);
    }
    Ok(m)
}
