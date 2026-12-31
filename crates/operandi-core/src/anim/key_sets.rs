//! Key sets (KEY-SETS.md, KYS-01..20): named groups of channels, and also of
//! items, whose own Key button keys every member channel at once. A current
//! key set limits nothing else: Key Selected Channels, Key Items, Auto Key
//! and the next and previous key work as without one (KYS-11).
//!
//! Every change is one undo step; choosing the current set is not, as with
//! channel sets (channel_sets.rs), but it saves with the scene.
use super::actors::commands::{id, is_none, items, text};
use crate::animation::{self, ChannelKey};
use crate::channel_sets::{MAX_MEMBERS, MAX_NAME};
use crate::{Command, Editor, Result, Scene};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeSet;

type Args = Map<String, Value>;

/// One key set (KYS-01).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeySet {
    /// From the scene's item id counter, so renames keep links.
    pub id: u64,
    pub name: String,
    /// In the order they were added.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channels: Vec<ChannelKey>,
    /// Whole items. The Key button passes them by (KYS-10).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub items: BTreeSet<u64>,
}

/// No key set is current (KYS-05, KYS-10).
pub const NO_CURRENT: &str = "No current key set (make or pick one first)";
/// Nothing for Add and Remove to act on.
pub const NO_CHANNELS: &str = "Select channels first (click a property's label)";
/// The Key button on a set of items only (KYS-10).
pub const NO_MEMBER_CHANNELS: &str = "The key set has no channels to key";

/// Whether the scene needs a build that knows key sets.
pub(crate) fn has_key_sets(scene: &Scene) -> bool {
    !scene.animation.key_sets.is_empty() || scene.animation.current_key_set.is_some()
}

impl Scene {
    pub fn key_set(&self, id: u64) -> Option<&KeySet> {
        self.animation.key_sets.iter().find(|s| s.id == id)
    }
    /// The current key set, when there is one.
    pub fn current_key_set(&self) -> Option<&KeySet> {
        self.key_set(self.animation.current_key_set?)
    }
    fn key_set_mut(&mut self, id: u64) -> Result<&mut KeySet> {
        let mut sets = self.animation.key_sets.iter_mut();
        sets.find(|s| s.id == id)
            .ok_or_else(|| format!("No key set {id}"))
    }
    /// Members whose item or channel is gone leave their sets, as they leave
    /// channel sets; an empty set stays.
    pub(crate) fn prune_key_sets(&mut self) {
        if self.animation.key_sets.is_empty() {
            return;
        }
        let mut sets = self.animation.key_sets.clone();
        for set in &mut sets {
            set.channels.retain(|k| animation::read(self, k).is_some());
            set.items.retain(|id| self.owns_channels(*id));
        }
        if sets != self.animation.key_sets {
            self.animation.key_sets = sets;
        }
    }
    fn free_key_set_name(&self, base: &str) -> String {
        crate::user_defaults::free_name(base, |n| {
            self.animation.key_sets.iter().any(|s| s.name == n)
        })
    }
}

fn checked_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the key set a name".into());
    }
    if name.len() > MAX_NAME {
        return Err(format!("A key set name is at most {MAX_NAME} bytes"));
    }
    Ok(name.to_owned())
}

/// The set a line names (`set:`), else the current one.
fn set_id(e: &Editor, a: &Args) -> Result<u64> {
    match id(a, "set")? {
        Some(id) => match e.scene.key_set(id) {
            Some(set) => Ok(set.id),
            None => Err(format!("No key set {id}")),
        },
        None => e
            .scene
            .current_key_set()
            .map(|s| s.id)
            .ok_or_else(|| NO_CURRENT.into()),
    }
}

/// `items:`, else the selected items; each one the scene has.
fn named_items(e: &Editor, a: &Args) -> Result<Vec<u64>> {
    let list = items(e, a)?;
    match list.iter().find(|id| !e.scene.owns_channels(**id)) {
        Some(gone) => Err(format!("No item {gone}")),
        None if list.is_empty() => Err("Select items first".into()),
        None => Ok(list),
    }
}

fn named_channels(e: &Editor, a: &Args) -> Result<Vec<ChannelKey>> {
    match crate::channel_sets::channels(e, a)? {
        list if list.is_empty() => Err(NO_CHANNELS.into()),
        list => Ok(list),
    }
}

/// What New puts in the set (KYS-03): nothing, unless the line says.
fn content(e: &Editor, a: &Args) -> Result<(Vec<ChannelKey>, Vec<u64>)> {
    let given = if a.contains_key("channels") {
        "channels"
    } else if a.contains_key("items") {
        "items"
    } else {
        "empty"
    };
    match text(a, "from").unwrap_or(given) {
        "empty" => Ok((Vec::new(), Vec::new())),
        "items" => Ok((Vec::new(), named_items(e, a)?)),
        "channels" => Ok((named_channels(e, a)?, Vec::new())),
        other => Err(format!("from is empty, items or channels, not \"{other}\"")),
    }
}

/// What Add and Remove act on: whole items when the line names them, else
/// channels (KYS-01).
fn members(e: &Editor, a: &Args) -> Result<(Vec<ChannelKey>, Vec<u64>)> {
    if a.contains_key("items") {
        return Ok((Vec::new(), named_items(e, a)?));
    }
    Ok((named_channels(e, a)?, Vec::new()))
}

impl KeySet {
    fn add(&mut self, channels: Vec<ChannelKey>, items: Vec<u64>) -> Result<()> {
        for k in channels {
            if !self.channels.contains(&k) {
                self.channels.push(k);
            }
        }
        self.items.extend(items);
        if self.channels.len() + self.items.len() > MAX_MEMBERS {
            return Err(format!("A key set holds at most {MAX_MEMBERS} members"));
        }
        Ok(())
    }
}

/// One undoable change, recorded under `label`; `same` is the message when
/// nothing changed.
fn step(
    e: &mut Editor,
    label: &str,
    same: &str,
    edit: impl FnOnce(&mut Scene) -> Result<()>,
) -> Result<()> {
    let before = e.scene.clone();
    let done = edit(&mut e.scene);
    if done.is_ok() && e.scene == before {
        return Err(same.into());
    }
    if done.is_err() {
        e.scene = before;
        return done;
    }
    e.record(label.into(), before);
    Ok(())
}

/// KYS-03: a new set is the current one, whatever was, and the channel
/// selection is cleared.
fn create(e: &mut Editor, a: &Args) -> Result<()> {
    let name = checked_name(text(a, "name").unwrap_or("Key Set"))?;
    let (channels, items) = content(e, a)?;
    if e.scene.next_id >= u64::MAX - 1 {
        return Err("Scene item/identity budget exhausted".into());
    }
    step(e, "New Key Set", "", |s| {
        let mut set = KeySet {
            id: s.next_id,
            name: s.free_key_set_name(&name),
            channels: Vec::new(),
            items: BTreeSet::new(),
        };
        set.add(channels, items)?;
        s.next_id += 1;
        s.animation.current_key_set = Some(set.id);
        s.animation.key_sets.push(set);
        Ok(())
    })?;
    e.anim.selected_channels.clear();
    Ok(())
}

/// The handler of every `operandi.keySet.*` line.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    match name {
        "operandi.keySet.new" => create(e, a)?,
        "operandi.keySet.add" => {
            let id = set_id(e, a)?;
            let (channels, items) = members(e, a)?;
            step(e, "Add to Key Set", "The key set has them already", |s| {
                s.key_set_mut(id)?.add(channels, items)
            })?;
        }
        "operandi.keySet.remove" => {
            let id = set_id(e, a)?;
            let (channels, items) = members(e, a)?;
            step(
                e,
                "Remove From Key Set",
                "The key set has none of them",
                |s| {
                    let set = s.key_set_mut(id)?;
                    set.channels.retain(|k| !channels.contains(k));
                    set.items.retain(|i| !items.contains(i));
                    Ok(())
                },
            )?;
        }
        "operandi.keySet.rename" => {
            let id = set_id(e, a)?;
            let name = checked_name(text(a, "name").ok_or("Give name")?)?;
            step(e, "Rename Key Set", "It has that name already", |s| {
                let mut sets = s.animation.key_sets.iter();
                if sets.any(|x| x.id != id && x.name == name) {
                    return Err(format!("A key set is already called {name}"));
                }
                s.key_set_mut(id)?.name = name;
                Ok(())
            })?;
        }
        // KYS-04: no other set steps in, and the members stay.
        "operandi.keySet.delete" => {
            let id = set_id(e, a)?;
            step(e, "Delete Key Set", "", |s| {
                s.animation.key_sets.retain(|x| x.id != id);
                if s.animation.current_key_set == Some(id) {
                    s.animation.current_key_set = None;
                }
                Ok(())
            })?;
        }
        // KYS-04. View state, not an undo step.
        "operandi.keySet.current" => {
            e.scene.animation.current_key_set = if is_none(a, "set") {
                None
            } else {
                let id = id(a, "set")?.ok_or("Give set: an id or none")?;
                e.scene
                    .key_set(id)
                    .ok_or_else(|| format!("No key set {id}"))?;
                Some(id)
            };
        }
        // KYS-10: every member channel at the key time; items are ignored.
        "operandi.keySet.key" => {
            let id = set_id(e, a)?;
            let channels = e.scene.key_set(id).map(|s| s.channels.clone());
            match channels {
                Some(list) if !list.is_empty() => e.key_channels(&list, "Key Key Set")?,
                _ => return Err(NO_MEMBER_CHANNELS.into()),
            };
        }
        _ => return Err(format!("Unknown command {name}")),
    }
    Ok(None)
}
