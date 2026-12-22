//! Evaluating a take's clip stack into plain key curves (SHOT-Q3).
//!
//! The stack is compiled, not evaluated per draw: entering a shot (or
//! editing its strips) writes one curve per channel into the scene's
//! animation, so playback, the graph editor, render ranges and exports
//! see ordinary keys. A stack that is a single unchanged strip is copied
//! key for key (only moved in time), so edits can flow back into the
//! clip; anything else is sampled once per frame.
//!
//! Blend rules: replace mixes towards the clip by the weight; add and
//! subtract apply the clip's offset from the channel's rest value; scale
//! channels (`scl.*`) multiply by the clip's ratio to the rest value;
//! stepped (choice, on/off) channels never mix, they switch at weight 0.5.
//! Rotations mix per component (SHOT-Q4: no quaternion mixing yet).
use super::shot_list::{BlendMode, Clip, Extrapolation, Strip};
use crate::anim_curve::{Curve, Key, Slope};
use crate::animation::{AnimChannel, ChannelKey};
use crate::time_tick::FrameRate;
use std::collections::BTreeMap;

/// Weights at or below this count as zero.
const EPS: f64 = 1e-9;
/// Most frames one compile samples per channel.
pub const MAX_SAMPLES: usize = 200_000;

/// How a channel's values combine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Additive,
    Scale,
    Discrete,
}

fn kind(key: &ChannelKey, curve: &Curve) -> Kind {
    if curve.stepped {
        return Kind::Discrete;
    }
    if key.channel.starts_with("scl.") || key.channel.contains(".scl.") {
        Kind::Scale
    } else {
        Kind::Additive
    }
}

/// One channel's value after a strip at weight `w`.
fn blend(prev: f64, val: f64, rest: f64, w: f64, mode: BlendMode, kind: Kind) -> f64 {
    if w <= EPS {
        return prev;
    }
    if kind == Kind::Discrete {
        return if w >= 0.5 { val } else { prev };
    }
    let ratio = || (rest.abs() > EPS && val / rest > 0.).then(|| val / rest);
    match mode {
        BlendMode::Replace => prev + (val - prev) * w,
        BlendMode::Multiply => match ratio() {
            Some(r) => prev * r.powf(w),
            None => prev + (val - rest) * w,
        },
        BlendMode::Add if kind == Kind::Scale => match ratio() {
            Some(r) => prev * r.powf(w),
            None => prev + (val - rest) * w,
        },
        BlendMode::Add => prev + (val - rest) * w,
        BlendMode::Subtract if kind == Kind::Scale => match ratio() {
            Some(r) => prev * r.powf(-w),
            None => prev - (val - rest) * w,
        },
        BlendMode::Subtract => prev - (val - rest) * w,
    }
}

/// Where scene frame `f` falls in the strip's clip: (clip frame, loop
/// cycles), or `None` when the strip has no effect there.
pub fn local_frame(s: &Strip, f: f64) -> Option<(f64, i64)> {
    if !s.time_map.is_empty() {
        return map_time(s, f);
    }
    let span = (s.src_out - s.src_in).abs().max(EPS);
    let window = s.end() - s.start;
    let mut d = f - s.start;
    let outside = d < -EPS || d > window + EPS;
    if outside {
        if s.extrapolation == Extrapolation::None {
            return None;
        }
        if !s.extrapolation.loops() || s.length.is_some() {
            d = d.clamp(0., window);
        }
    }
    let local = d * s.speed.abs();
    let (rem, wraps) = if s.extrapolation.loops() {
        let wraps = (local / span).floor();
        let mut rem = local - wraps * span;
        let mut wraps = wraps as i64;
        if rem >= span - EPS && local > EPS {
            // An exact cycle end: the next cycle's start, not a hair before.
            wraps += 1;
            rem -= span;
        }
        (rem.max(0.), wraps)
    } else {
        (local.clamp(0., span), 0)
    };
    let backwards = (s.reverse != (s.speed < 0.)) != (s.src_out < s.src_in);
    let (lo, hi) = (s.src_in.min(s.src_out), s.src_in.max(s.src_out));
    Some((if backwards { hi - rem } else { lo + rem }, wraps))
}

fn map_time(s: &Strip, f: f64) -> Option<(f64, i64)> {
    let rows = &s.time_map;
    let (first, last) = (rows[0], rows[rows.len() - 1]);
    if (f < first.0 || f > last.0) && s.extrapolation == Extrapolation::None {
        return None;
    }
    if f <= first.0 {
        return Some((first.1, 0));
    }
    if f >= last.0 {
        return Some((last.1, 0));
    }
    for w in rows.windows(2) {
        let ((f0, c0), (f1, c1)) = (w[0], w[1]);
        if f >= f0 && f <= f1 {
            let t = if f1 - f0 > EPS {
                (f - f0) / (f1 - f0)
            } else {
                0.
            };
            return Some((c0 + (c1 - c0) * t, 0));
        }
    }
    None
}

/// The strip's weight at scene frame `f` (fades included).
pub fn weight_at(s: &Strip, f: f64) -> f64 {
    if s.mute {
        return 0.;
    }
    let inside = f - s.start;
    let mut w = if s.ramp.is_empty() {
        s.weight
    } else {
        ramp_value(&s.ramp, inside)
    };
    let end = s.end();
    if s.blend_in > EPS && inside < s.blend_in {
        w *= (inside / s.blend_in).clamp(0., 1.);
    }
    if s.blend_out > EPS && end - f < s.blend_out {
        w *= ((end - f) / s.blend_out).clamp(0., 1.);
    }
    w.clamp(0., 1.)
}

fn ramp_value(ramp: &[(f64, f64)], x: f64) -> f64 {
    let (first, last) = (ramp[0], ramp[ramp.len() - 1]);
    if x <= first.0 {
        return first.1;
    }
    if x >= last.0 {
        return last.1;
    }
    for w in ramp.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        if x >= x0 && x <= x1 {
            let t = if x1 - x0 > EPS {
                (x - x0) / (x1 - x0)
            } else {
                0.
            };
            return y0 + (y1 - y0) * t;
        }
    }
    last.1
}

/// What a compile needs besides the strips.
pub struct Inputs<'a> {
    pub rate: FrameRate,
    pub clips: &'a [Clip],
    /// What lies under the stack per channel (the scene's own animation
    /// before the shot), and rest values.
    pub base: &'a BTreeMap<ChannelKey, AnimChannel>,
    /// Rest values for channels with no base curve.
    pub rest: &'a dyn Fn(&ChannelKey) -> f64,
    /// Frames to sample (inclusive).
    pub range: (i64, i64),
}

/// One channel a strip writes: the clip's channel and where it lands.
struct Source<'a> {
    strip: &'a Strip,
    clip: &'a AnimChannel,
}

/// Whether strip `s` has ended at `f` and a later strip on its track
/// starts there: butted strips (a split) play one at a time, not both.
fn handed_over(list: &[Source], s: &Strip, f: f64) -> bool {
    f >= s.end() - EPS
        && list.iter().any(|o| {
            o.strip.id != s.id
                && o.strip.track == s.track
                && o.strip.start > s.start
                && o.strip.start <= f + EPS
        })
}

/// The stack's strips that play, bottom track first.
fn playing(strips: &[Strip]) -> Vec<&Strip> {
    let mut v: Vec<&Strip> = strips.iter().filter(|s| !s.mute).collect();
    v.sort_by(|a, b| a.track.cmp(&b.track).then(a.start.total_cmp(&b.start)));
    v
}

/// Channel → the strips that write it, in stack order.
fn sources<'a>(strips: &[&'a Strip], clips: &'a [Clip]) -> BTreeMap<ChannelKey, Vec<Source<'a>>> {
    let mut out: BTreeMap<ChannelKey, Vec<Source<'a>>> = BTreeMap::new();
    for s in strips {
        let Some(clip) = clips.iter().find(|c| c.id == s.clip) else {
            continue;
        };
        for c in &clip.channels {
            if !s.passes_mask(&c.key.channel) {
                continue;
            }
            let mut key = c.key.clone();
            if let Some(to) = s.bind.get(&key.item) {
                key.item = *to;
            }
            out.entry(key).or_default().push(Source {
                strip: s,
                clip: &c.channel,
            });
        }
    }
    out
}

/// Compiles the strips into one curve per channel they write.
pub fn compile(strips: &[Strip], inp: &Inputs) -> crate::Result<BTreeMap<ChannelKey, Curve>> {
    let play = playing(strips);
    let src = sources(&play, inp.clips);
    if play.len() == 1 && play[0].is_plain() && play[0].extrapolation == Extrapolation::None {
        return Ok(shifted(play[0], &src, inp.rate));
    }
    let (f0, f1) = inp.range;
    if f1 < f0 || (f1 - f0) as usize > MAX_SAMPLES {
        return Err("The shot's frame range is too long to compile".into());
    }
    let mut out = BTreeMap::new();
    for (key, list) in &src {
        let base = inp.base.get(key);
        let rest = base.map_or_else(|| (inp.rest)(key), |b| b.rest);
        let stepped = list.iter().any(|s| s.clip.curve.stepped);
        let k = kind(key, &list[0].clip.curve);
        let mut curve = Curve {
            stepped,
            ..Curve::default()
        };
        for f in f0..=f1 {
            let t = inp.rate.tick_of(f);
            let mut v = base.map_or(rest, |b| b.curve.value_at(t));
            for s in list {
                if handed_over(list, s.strip, f as f64) {
                    continue;
                }
                let Some((cf, wraps)) = local_frame(s.strip, f as f64) else {
                    continue;
                };
                let w = weight_at(s.strip, f as f64);
                let mut val = s
                    .clip
                    .curve
                    .value_at(crate::animation::at_frames(inp.rate, cf));
                if s.strip.extrapolation == Extrapolation::LoopOffset && k != Kind::Discrete {
                    val += wraps as f64 * cycle_delta(s.strip, s.clip, inp.rate);
                }
                v = blend(v, val, rest, w, s.strip.mode, k);
            }
            curve.keys.push(sample_key(t, v, stepped));
        }
        out.insert(key.clone(), curve);
    }
    Ok(out)
}

fn cycle_delta(s: &Strip, c: &AnimChannel, rate: FrameRate) -> f64 {
    let at = |f: f64| c.curve.value_at(crate::animation::at_frames(rate, f));
    let d = at(s.src_out) - at(s.src_in);
    if s.reverse != (s.src_out < s.src_in) {
        -d
    } else {
        d
    }
}

fn sample_key(t: crate::time_tick::Tick, v: f64, stepped: bool) -> Key {
    let mut k = Key::new(t, v + 0.);
    let s = if stepped {
        Slope::Stepped
    } else {
        Slope::Linear
    };
    k.slope_in = s;
    k.slope_out = s;
    k
}

/// A plain strip: the clip's keys moved by `start - src_in` frames, cut to
/// its window.
fn shifted(
    s: &Strip,
    src: &BTreeMap<ChannelKey, Vec<Source>>,
    rate: FrameRate,
) -> BTreeMap<ChannelKey, Curve> {
    let offset = s.start - s.src_in;
    let (lo, hi) = (s.src_in.min(s.src_out), s.src_in.max(s.src_out));
    src.iter()
        .map(|(key, list)| {
            let mut curve = list[0].clip.curve.clone();
            curve.keys.retain(|k| {
                let f = crate::animation::frames(rate, k.time);
                f >= lo - EPS && f <= hi + EPS
            });
            for k in &mut curve.keys {
                let f = crate::animation::frames(rate, k.time) + offset;
                k.time = crate::animation::at_frames(rate, f);
            }
            (key.clone(), curve)
        })
        .collect()
}

/// The reverse of [`shifted`]: a result curve moved back into clip time.
pub fn unshift(s: &Strip, curve: &Curve, rate: FrameRate) -> Curve {
    let offset = s.start - s.src_in;
    let mut c = curve.clone();
    for k in &mut c.keys {
        let f = crate::animation::frames(rate, k.time) - offset;
        k.time = crate::animation::at_frames(rate, f);
    }
    c
}

/// The frames a stack covers: first strip start to last strip end,
/// rounded outwards; `None` with no playing strip.
pub fn stack_range(strips: &[Strip]) -> Option<(i64, i64)> {
    let play = playing(strips);
    let a = play.iter().map(|s| s.start).fold(f64::INFINITY, f64::min);
    let b = play
        .iter()
        .map(|s| s.end())
        .fold(f64::NEG_INFINITY, f64::max);
    (a.is_finite() && b.is_finite()).then(|| (a.floor() as i64, b.ceil() as i64))
}
