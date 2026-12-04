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
//! Version 1 files (the whole map, action -> chord) still load through
//! `input::load_bindings`'s migrations; the next save writes version 2.
use crate::input_devices::input;
use crate::input_devices::keymap::{Binding, Scope};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The file format this build writes.
pub const VERSION: u32 = 2;

/// An action -> chord map (the Input Map's rows).
pub type Actions = BTreeMap<String, String>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct KeymapFile {
    pub version: u32,
    /// Keys the user added (or moved a factory key to).
    #[serde(default)]
    pub bindings: Vec<Binding>,
    /// Factory keys the user took away (IM-41's "(none)").
    #[serde(default)]
    pub removed: Vec<Binding>,
}

/// The binding an Input Map row stands for.
fn action_binding(action: &str, chord: &str) -> Binding {
    Binding {
        chord: chord.to_owned(),
        command: input::items_list_command(action)
            .unwrap_or(action)
            .to_owned(),
        scope: Scope::of_action(action),
    }
}

/// The Input Map row a saved binding belongs to: the action whose
/// command and default scope it has.
fn binding_action(binding: &Binding, factory: &Actions) -> String {
    let panel_row = format!("{}{}", input::ITEMS_LIST_PREFIX, binding.command);
    [binding.command.clone(), panel_row]
        .into_iter()
        .find(|action| factory.contains_key(action) && Scope::of_action(action) == binding.scope)
        .unwrap_or_else(|| binding.command.clone())
}

/// What `actions` changes from the factory map.
pub fn diff(actions: &Actions) -> KeymapFile {
    let factory = input::default_bindings();
    let mut file = KeymapFile {
        version: VERSION,
        ..Default::default()
    };
    for (action, chord) in actions {
        let default = factory.get(action).map(String::as_str).unwrap_or("");
        if chord == default {
            continue;
        }
        if !default.is_empty() {
            file.removed.push(action_binding(action, default));
        }
        if !chord.is_empty() {
            file.bindings.push(action_binding(action, chord));
        }
    }
    // A factory action missing from the map (never the case for a map the
    // app made) keeps its factory key.
    file
}

/// The action map `file` makes from today's factory keys.
pub fn apply(file: &KeymapFile) -> Actions {
    let factory = input::default_bindings();
    let mut actions = factory.clone();
    let mut changed = std::collections::BTreeSet::new();
    for gone in &file.removed {
        let action = binding_action(gone, &factory);
        if actions.get(&action) == Some(&gone.chord) {
            actions.insert(action.clone(), String::new());
            changed.insert(action);
        }
    }
    for added in &file.bindings {
        let action = binding_action(added, &factory);
        actions.insert(action.clone(), added.chord.clone());
        changed.insert(action);
    }
    // A factory key that would clash with one of the user's own keys
    // starts unassigned (see the module comment). One that is more or
    // less specific than the user's key doesn't clash: both stay, and the
    // more specific wins where both apply (IM-22, Jason 2026-12-04 "warn
    // and keep both"), as the Input Map allowed when it was saved.
    for (action, chord) in factory.iter().filter(|(_, c)| !c.is_empty()) {
        if changed.contains(action) {
            continue;
        }
        let taken = changed.iter().any(|mine| {
            let theirs = &actions[mine];
            !theirs.is_empty()
                && crate::input_map_editor::same_chord(theirs, chord)
                && input::keys_clash(mine, action)
        });
        if taken {
            actions.insert(action.clone(), String::new());
        }
    }
    actions
}

/// A version 2 file's map, or `None` for anything else (a version 1 map,
/// a damaged file).
pub fn parse(bytes: &[u8]) -> Option<Actions> {
    let file: KeymapFile = serde_json::from_slice(bytes).ok()?;
    (file.version >= VERSION).then(|| apply(&file))
}

/// `actions` as the file's bytes.
pub fn to_json(actions: &Actions) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(&diff(actions)).map_err(|e| e.to_string())
}
