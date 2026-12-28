//! The shot list's data (see `shots/README.md`).
//!
//! One row per shot. A shot only *picks* what the scene already has: a
//! camera, a frame range, and a pass in each pass group the list shows as
//! a column. It never stores scene changes: a pass edited while a shot is
//! entered changes for every shot that picks it, as Render Passes do.
//!
//! Saved with the scene (native version 182). Original Operandi design
//! (no Modo spec); provisional choices are SHOT-Q* in
//! docs/SPECIFICATION_QUESTIONS.md.
use crate::time_tick::Tick;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Longest code, name, status, template or free column, bytes.
pub const MAX_TEXT: usize = 256;
/// Longest note, bytes.
pub const MAX_NOTE: usize = 64 * 1024;
/// Most shots in a list, and most pass group columns.
pub const MAX_ROWS: usize = 10_000;
/// Longest frame range a shot may cover.
pub const MAX_FRAMES: i64 = 1_000_000;
/// Most pictures one shot's pass combinations may expand to.
pub const MAX_MATRIX: usize = 100_000;

fn yes() -> bool {
    true
}
fn is_yes(b: &bool) -> bool {
    *b
}

/// Everything in the Shots panel (`Scene::shots`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shots {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shots: Vec<Shot>,
    /// Pass groups shown as columns, in column order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<u64>,
    /// The shot entered now, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<Active>,
    /// The selected row (view state, saved so a scene reopens on it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<u64>,
    /// Output name template for renders (DEFAULT_TEMPLATE when empty).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub template: String,
}

impl Shots {
    pub fn is_default(&self) -> bool {
        *self == Shots::default()
    }
    pub fn shot(&self, id: u64) -> Option<&Shot> {
        self.shots.iter().find(|s| s.id == id)
    }
    pub fn shot_mut(&mut self, id: u64) -> Option<&mut Shot> {
        self.shots.iter_mut().find(|s| s.id == id)
    }
}

/// The shot entered now, and what entering it replaced.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Active {
    pub shot: u64,
    /// The scene range and render camera before entering; leaving puts
    /// them back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Before>,
    /// The camera the shot renders through, over the render camera's own
    /// channel (render_camera_channel.rs). Leaving drops it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Before {
    pub start: Tick,
    pub end: Tick,
    /// Only in files from before `Active::camera`: the render camera the
    /// shot replaced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<u64>,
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
    /// First and last frame (equal for a still); `None` keeps the scene's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frames: Option<(i64, i64)>,
    /// The render camera; `None` keeps the scene's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<u64>,
    /// Pass group → the passes picked. One: that pass. Several: the shot
    /// renders once per combination (product stills). Absent: the group
    /// stays as it is.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub passes: BTreeMap<u64, Vec<u64>>,
    /// Combinations left out (a pass id per multi-pick group, in column
    /// order).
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
}

impl Shot {
    pub fn new(id: u64, code: String) -> Shot {
        Shot {
            id,
            code,
            name: String::new(),
            frames: None,
            camera: None,
            passes: BTreeMap::new(),
            skip: Vec::new(),
            note: String::new(),
            status: String::new(),
            render: true,
            extra: BTreeMap::new(),
        }
    }
    /// The groups (in column order) this shot picks several passes in.
    pub fn multi_groups(&self, order: &[u64]) -> Vec<u64> {
        order
            .iter()
            .copied()
            .filter(|g| self.passes.get(g).is_some_and(|v| v.len() > 1))
            .collect()
    }
}

/// Checks limits a loaded file could break.
pub fn validate(s: &Shots) -> crate::Result<()> {
    let long = |t: &str| t.len() > MAX_TEXT;
    if s.shots.len() > MAX_ROWS || s.groups.len() > MAX_ROWS || long(&s.template) {
        return Err("The shot list is too large".into());
    }
    for sh in &s.shots {
        let text = long(&sh.code) || long(&sh.name) || long(&sh.status);
        let extra = sh.extra.len() > MAX_ROWS || sh.extra.iter().any(|(k, v)| long(k) || long(v));
        if text || extra || sh.note.len() > MAX_NOTE {
            return Err(format!("Shot {} has a field that is too long", sh.code));
        }
        if sh
            .frames
            .is_some_and(|(a, b)| b < a || b.saturating_sub(a) > MAX_FRAMES)
        {
            return Err(format!("Shot {} has an invalid frame range", sh.code));
        }
    }
    Ok(())
}
