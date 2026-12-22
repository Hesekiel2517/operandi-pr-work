//! The shot list's data: sequences of shots, each shot's takes, the clips
//! the takes play and the strips that place them (see `shots/README.md`).
//!
//! - A **Look** is a render pass group marked `look` in the shot list; its
//!   passes are the Look's options. A shot picks one option per Look (or
//!   several for a still's matrix), else inherits its sequence's default.
//! - A **clip** holds key curves for any items and layers, keyed by
//!   channel. It belongs to no actor; a strip can rebind its items.
//! - A **take** is one version of a shot: its own clip stack (strips),
//!   and optional overrides of the shot's camera, frames and Looks.
//!
//! Saved with the scene (native version 180). Original Operandi design
//! (no Modo spec); provisional choices are SHOT-Q* in
//! docs/SPECIFICATION_QUESTIONS.md.
use crate::anim_curve::Curve;
use crate::animation::{AnimChannel, ChannelKey};
use crate::time_tick::{FrameRate, Tick};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Longest name, code, status or template, bytes.
pub const MAX_TEXT: usize = 256;
/// Longest note, bytes.
pub const MAX_NOTE: usize = 64 * 1024;
/// Most sequences, shots per sequence, takes per shot or strips per take.
pub const MAX_ROWS: usize = 10_000;
/// Most clips in a scene.
pub const MAX_CLIPS: usize = 10_000;
/// Longest frame span a shot or strip may cover.
pub const MAX_FRAMES: f64 = 1_000_000.;
/// Most pictures one product matrix may expand to.
pub const MAX_MATRIX: usize = 100_000;

fn yes() -> bool {
    true
}
fn is_yes(b: &bool) -> bool {
    *b
}
fn one() -> f64 {
    1.
}
fn is_one(v: &f64) -> bool {
    *v == 1.
}
fn is_zero(v: &f64) -> bool {
    *v == 0.
}

/// Everything in the Shots panel (`Scene::shots`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shots {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sequences: Vec<Sequence>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<Clip>,
    /// Pass groups used as Looks, in column order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub looks: Vec<u64>,
    /// The shot the scene shows now, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<Active>,
    /// The selected row (view state, saved so a scene reopens on it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<u64>,
    /// Output name template for renders (`{code}_{take}` when empty).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub template: String,
}

impl Shots {
    pub fn is_default(&self) -> bool {
        *self == Shots::default()
    }
}

/// The shot the scene shows, and what it replaced.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Active {
    pub shot: u64,
    pub take: u64,
    /// Tweak mode: the strip (by id) whose clip is edited on its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tweak: Option<u64>,
    /// What the scene animated before the shot was entered, for every
    /// channel the shot's clips write (`None`: it had no curve). Leaving
    /// puts these back.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub base: Vec<BaseChannel>,
    /// The curves the stack produced, so edits can be told apart from them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub compiled: Vec<CompiledChannel>,
    /// The scene range, current time and render camera before entering.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Before>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BaseChannel {
    pub key: ChannelKey,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<AnimChannel>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompiledChannel {
    pub key: ChannelKey,
    pub curve: Curve,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Before {
    pub start: Tick,
    pub end: Tick,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<u64>,
}

/// A folder of shots with defaults its shots inherit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sequence {
    pub id: u64,
    pub name: String,
    /// Look (pass group) → default option (pass).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub looks: BTreeMap<u64, u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shots: Vec<Shot>,
    /// Folded in the list (view state).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub folded: bool,
}

/// One row of the shot list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shot {
    pub id: u64,
    /// The stable key CSV import matches rows by (`SH010`).
    pub code: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// First and last frame; `None` follows the strips (one frame for a
    /// still with none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frames: Option<(i64, i64)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<u64>,
    /// Look → the options picked. One option: that option. Several: a
    /// product matrix (the shot renders every combination). Absent: the
    /// sequence's default, else the Look stays as it is.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub looks: BTreeMap<u64, Vec<u64>>,
    /// Matrix combinations left out (each a pass id per matrix Look, in
    /// Look column order).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skip: Vec<Vec<u64>>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub status: String,
    /// Ticked for Render Marked.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub render: bool,
    /// Free CSV columns kept for templates (`{client}`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub extra: BTreeMap<String, String>,
    pub takes: Vec<Take>,
    pub active_take: u64,
}

/// One version of a shot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Take {
    pub id: u64,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub strips: Vec<Strip>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frames: Option<(i64, i64)>,
    /// Look → option, overriding the shot's pick.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub looks: BTreeMap<u64, u64>,
}

/// Reusable animation: key curves for any channels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    pub id: u64,
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channels: Vec<ClipChannel>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipChannel {
    pub key: ChannelKey,
    pub channel: AnimChannel,
}

impl Clip {
    /// First and last key time over all channels, in frames.
    pub fn extent(&self, rate: FrameRate) -> Option<(f64, f64)> {
        let mut out: Option<(f64, f64)> = None;
        for c in &self.channels {
            let (Some(a), Some(b)) = (c.channel.curve.keys.first(), c.channel.curve.keys.last())
            else {
                continue;
            };
            let (a, b) = (
                crate::animation::frames(rate, a.time),
                crate::animation::frames(rate, b.time),
            );
            out = Some(match out {
                None => (a, b),
                Some((x, y)) => (x.min(a), y.max(b)),
            });
        }
        out
    }
    pub fn channel(&self, key: &ChannelKey) -> Option<&AnimChannel> {
        self.channels
            .iter()
            .find(|c| &c.key == key)
            .map(|c| &c.channel)
    }
    /// The items its channels name (layers left out), sorted, once each.
    pub fn items(&self) -> Vec<u64> {
        let mut v: Vec<u64> = self
            .channels
            .iter()
            .filter(|c| c.key.layer_id().is_none())
            .map(|c| c.key.item)
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }
}

/// How a strip combines with what lies under it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BlendMode {
    #[default]
    Replace,
    Add,
    Multiply,
    Subtract,
}

impl BlendMode {
    pub const ALL: [BlendMode; 4] = [
        BlendMode::Replace,
        BlendMode::Add,
        BlendMode::Multiply,
        BlendMode::Subtract,
    ];
    pub fn name(self) -> &'static str {
        match self {
            BlendMode::Replace => "replace",
            BlendMode::Add => "add",
            BlendMode::Multiply => "multiply",
            BlendMode::Subtract => "subtract",
        }
    }
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|m| m.name().eq_ignore_ascii_case(word.trim()))
    }
    fn is_replace(&self) -> bool {
        *self == BlendMode::Replace
    }
}

/// What a strip does outside its window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Extrapolation {
    /// Nothing: the strip has no effect outside its window.
    #[default]
    None,
    /// Its first and last values are held.
    Hold,
    /// It repeats.
    Loop,
    /// It repeats, each cycle continuing from where the last ended (root
    /// motion).
    LoopOffset,
}

impl Extrapolation {
    pub const ALL: [Extrapolation; 4] = [
        Extrapolation::None,
        Extrapolation::Hold,
        Extrapolation::Loop,
        Extrapolation::LoopOffset,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Extrapolation::None => "none",
            Extrapolation::Hold => "hold",
            Extrapolation::Loop => "loop",
            Extrapolation::LoopOffset => "loopOffset",
        }
    }
    pub fn parse(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|m| m.name().eq_ignore_ascii_case(word.trim()))
    }
    fn is_none(&self) -> bool {
        *self == Extrapolation::None
    }
    pub fn loops(self) -> bool {
        matches!(self, Extrapolation::Loop | Extrapolation::LoopOffset)
    }
}

/// A clip placed in a take's stack (frames are scene frames; `src_*`
/// are the clip's own frames).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Strip {
    pub id: u64,
    pub clip: u64,
    /// Higher tracks lie on top.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub track: u32,
    /// The scene frame the window starts at.
    pub start: f64,
    /// The part of the clip it plays.
    pub src_in: f64,
    pub src_out: f64,
    /// Playback speed (2 = twice as fast, so half as long).
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub speed: f64,
    /// Frames the strip lasts when it loops (`None`: one pass).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse: bool,
    #[serde(default, skip_serializing_if = "BlendMode::is_replace")]
    pub mode: BlendMode,
    #[serde(default, skip_serializing_if = "Extrapolation::is_none")]
    pub extrapolation: Extrapolation,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub weight: f64,
    /// Weight ramp: (frame inside the strip, weight) points; empty uses
    /// `weight`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ramp: Vec<(f64, f64)>,
    /// Frames to fade in at the start and out at the end.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub blend_in: f64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub blend_out: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mute: bool,
    /// Channel names it may write (`rot.*`, `pos.Y`); empty: all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mask: Vec<String>,
    /// Time map: (scene frame, clip frame) rows; replaces speed and
    /// reverse when set (speed curves, freezes).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub time_map: Vec<(f64, f64)>,
    /// Item rebinding: the clip's item → the item this strip moves.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bind: BTreeMap<u64, u64>,
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

impl Strip {
    pub fn new(id: u64, clip: u64, start: f64, src: (f64, f64)) -> Strip {
        Strip {
            id,
            clip,
            track: 0,
            start,
            src_in: src.0,
            src_out: src.1,
            speed: 1.,
            length: None,
            reverse: false,
            mode: BlendMode::Replace,
            extrapolation: Extrapolation::None,
            weight: 1.,
            ramp: Vec::new(),
            blend_in: 0.,
            blend_out: 0.,
            mute: false,
            mask: Vec::new(),
            time_map: Vec::new(),
            bind: BTreeMap::new(),
        }
    }
    /// Frames one pass of the clip lasts on the scene's timeline.
    pub fn pass_frames(&self) -> f64 {
        (self.src_out - self.src_in).abs() / self.speed.abs().max(1e-6)
    }
    /// The scene frame the window ends at.
    pub fn end(&self) -> f64 {
        if let Some((f, _)) = self.time_map.last() {
            return *f;
        }
        self.start + self.length.unwrap_or_else(|| self.pass_frames())
    }
    /// Whether it plays its clip unchanged, only moved in time: edits to
    /// the result can then go straight back into the clip.
    pub fn is_plain(&self) -> bool {
        self.speed == 1.
            && !self.reverse
            && self.mode == BlendMode::Replace
            && self.weight == 1.
            && self.ramp.is_empty()
            && self.blend_in == 0.
            && self.blend_out == 0.
            && !self.mute
            && self.mask.is_empty()
            && self.time_map.is_empty()
            && self.bind.is_empty()
            && !self.extrapolation.loops()
    }
    /// Whether channel `name` passes the strip's mask.
    pub fn passes_mask(&self, name: &str) -> bool {
        self.mask.is_empty() || self.mask.iter().any(|m| mask_matches(m, name))
    }
}

/// `rot.*` matches `rot.X`; `*` everything; otherwise exact (any case).
pub fn mask_matches(pattern: &str, name: &str) -> bool {
    let p = pattern.trim();
    match p.strip_suffix('*') {
        Some(head) => name
            .to_ascii_lowercase()
            .starts_with(&head.to_ascii_lowercase()),
        None => p.eq_ignore_ascii_case(name),
    }
}

impl Shot {
    pub fn take(&self, id: u64) -> Option<&Take> {
        self.takes.iter().find(|t| t.id == id)
    }
    pub fn take_mut(&mut self, id: u64) -> Option<&mut Take> {
        self.takes.iter_mut().find(|t| t.id == id)
    }
    /// The take the shot plays (the first when the active one is gone).
    pub fn current_take(&self) -> Option<&Take> {
        self.take(self.active_take).or(self.takes.first())
    }
    /// One frame and no strips: a product still.
    pub fn is_still(&self) -> bool {
        matches!(self.frames, Some((a, b)) if a == b)
            || (self.frames.is_none() && self.takes.iter().all(|t| t.strips.is_empty()))
    }
    /// The Looks this shot picks more than one option for (its matrix).
    pub fn matrix_looks(&self, order: &[u64]) -> Vec<u64> {
        order
            .iter()
            .copied()
            .filter(|g| self.looks.get(g).is_some_and(|v| v.len() > 1))
            .collect()
    }
}

/// Checks limits a loaded file could break.
pub fn validate(s: &Shots) -> crate::Result<()> {
    let long = |t: &str| t.len() > MAX_TEXT;
    if s.sequences.len() > MAX_ROWS || s.clips.len() > MAX_CLIPS || long(&s.template) {
        return Err("The shot list is too large".into());
    }
    for q in &s.sequences {
        if long(&q.name) || q.shots.len() > MAX_ROWS {
            return Err("A shot sequence is too large".into());
        }
        for sh in &q.shots {
            if long(&sh.code) || long(&sh.name) || long(&sh.status) || sh.note.len() > MAX_NOTE {
                return Err(format!("Shot {} has a field that is too long", sh.code));
            }
            if sh.takes.is_empty() || sh.takes.len() > MAX_ROWS {
                return Err(format!("Shot {} needs one to {MAX_ROWS} takes", sh.code));
            }
            for t in &sh.takes {
                validate_take(t)?;
            }
        }
    }
    for c in &s.clips {
        if long(&c.name) {
            return Err("A clip name is too long".into());
        }
    }
    Ok(())
}

fn validate_take(t: &Take) -> crate::Result<()> {
    if t.strips.len() > MAX_ROWS || t.note.len() > MAX_NOTE || t.name.len() > MAX_TEXT {
        return Err(format!("Take {} is too large", t.name));
    }
    for s in &t.strips {
        let finite = [s.start, s.src_in, s.src_out, s.speed, s.weight]
            .iter()
            .all(|v| v.is_finite());
        if !finite || s.speed == 0. || (s.end() - s.start).abs() > MAX_FRAMES {
            return Err(format!("A strip in take {} has an invalid timing", t.name));
        }
    }
    Ok(())
}
