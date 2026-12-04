//! input-map.json as a diff from the factory keys (input-map spec
//! 2026-12-04, G4 / IM-40..41).
//!
//! The file names only what the user changed: `bindings` they added and
//! factory `removed` ones they took away (a changed key is both). The
//! factory keys themselves are data in the app, so a key added in an
//! update simply arrives, unless it would clash with one of the user's
//! own keys (same chord, overlapping scope, equally specific): the user's
//! key keeps it and the newcomer starts unassigned (the rule the old
//! per-key migrations followed, now for every key).
//!
//! A factory key the user saw clash with one of their keys and kept
//! anyway (Jason 2026-12-04, "warn and keep both", IM-35) is listed under
//! `kept`, so it isn't mistaken for a newcomer.
//!
//! Extra keys (a command's second key, a panel key; IM-32) are saved the
//! same way, under `extras` and `extras_removed`.
//!
//! Version 1 files (the whole map, action -> chord) still load through
//! `input::load_bindings`'s migrations; the next save writes version 2.
use crate::input_devices::input;
use crate::input_devices::keymap::{self, Binding};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The file format this build writes.
pub const VERSION: u32 = 2;

/// An action -> chord map (the Input Map's rows).
pub type Actions = BTreeMap<String, String>;

/// Every key the user has: a chord per Input Map row, and the extra keys.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Keys {
    pub actions: Actions,
    pub extras: Vec<Binding>,
}

impl Keys {
    /// The factory keys.
    pub fn factory() -> Self {
        Self {
            actions: input::default_bindings(),
            extras: keymap::default_extra_keys(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct KeymapFile {
    pub version: u32,
    /// Keys the user added (or moved a factory key to).
    #[serde(default)]
    pub bindings: Vec<Binding>,
    /// Factory keys the user took away (IM-41's "(none)").
    #[serde(default)]
    pub removed: Vec<Binding>,
    /// Factory keys kept although one of the user's keys clashes with
    /// them (IM-35).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<Binding>,
    /// Extra keys the user added.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extras: Vec<Binding>,
    /// Factory extra keys the user took away.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extras_removed: Vec<Binding>,
}

/// Whether the user's key `mine` (row `action`) would take `chord` from
/// the factory row `other`: same chord, and they clash.
fn takes(mine: &str, theirs: &str, other: &str, chord: &str) -> bool {
    !theirs.is_empty()
        && crate::input_map_editor::same_chord(theirs, chord)
        && input::keys_clash(mine, other)
}

/// What `keys` changes from the factory keys.
pub fn diff(keys: &Keys) -> KeymapFile {
    let factory = Keys::factory();
    let mut file = KeymapFile {
        version: VERSION,
        ..Default::default()
    };
    let mut changed = vec![];
    for (action, chord) in &keys.actions {
        let default = factory
            .actions
            .get(action)
            .map(String::as_str)
            .unwrap_or("");
        if chord == default {
            continue;
        }
        changed.push(action);
        if !default.is_empty() {
            file.removed.push(Binding::row(action, default));
        }
        if !chord.is_empty() {
            file.bindings.push(Binding::row(action, chord));
        }
    }
    // An unchanged factory key that clashes with a changed one was kept
    // on purpose (the editor warned).
    for (action, chord) in &keys.actions {
        let unchanged = factory.actions.get(action) == Some(chord) && !chord.is_empty();
        if unchanged
            && changed
                .iter()
                .any(|mine| takes(mine, &keys.actions[*mine], action, chord))
        {
            file.kept.push(Binding::row(action, chord));
        }
    }
    file.extras = keys
        .extras
        .iter()
        .filter(|b| !factory.extras.contains(b))
        .cloned()
        .collect();
    file.extras_removed = factory
        .extras
        .iter()
        .filter(|b| !keys.extras.contains(b))
        .cloned()
        .collect();
    // A factory action missing from the map (never the case for a map the
    // app made) keeps its factory key.
    file
}

/// The keys `file` makes from today's factory keys.
pub fn apply(file: &KeymapFile) -> Keys {
    let factory = Keys::factory();
    let mut actions = factory.actions.clone();
    let mut changed = std::collections::BTreeSet::new();
    for gone in &file.removed {
        let action = gone.command.clone();
        if actions.get(&action) == Some(&gone.chord) {
            actions.insert(action.clone(), String::new());
            changed.insert(action);
        }
    }
    for added in &file.bindings {
        let action = added.command.clone();
        actions.insert(action.clone(), added.chord.clone());
        changed.insert(action);
    }
    // A factory key that would clash with one of the user's own keys
    // starts unassigned (see the module comment), unless the user kept
    // it. One that is more or less specific than the user's key doesn't
    // clash: both stay, and the more specific wins where both apply
    // (IM-22).
    for (action, chord) in factory.actions.iter().filter(|(_, c)| !c.is_empty()) {
        if changed.contains(action) || file.kept.contains(&Binding::row(action, chord)) {
            continue;
        }
        if changed
            .iter()
            .any(|mine| takes(mine, &actions[mine], action, chord))
        {
            actions.insert(action.clone(), String::new());
        }
    }
    let mut extras: Vec<Binding> = factory
        .extras
        .into_iter()
        .filter(|b| !file.extras_removed.contains(b))
        .collect();
    for added in &file.extras {
        if !extras.contains(added) {
            extras.push(added.clone());
        }
    }
    Keys { actions, extras }
}

/// A version 2 file's keys, or `None` for anything else (a version 1
/// map, a damaged file).
pub fn parse(bytes: &[u8]) -> Option<Keys> {
    let file: KeymapFile = serde_json::from_slice(bytes).ok()?;
    (file.version >= VERSION).then(|| apply(&file))
}

/// `keys` as the file's bytes.
pub fn to_json(keys: &Keys) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(&diff(keys)).map_err(|e| e.to_string())
}
