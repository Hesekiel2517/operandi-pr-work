//! Actors and actions (spec AA-01..36): an **actor** is a group of items or
//! single channels animated together, an **action** is one version of its
//! whole timeline (walk, run, idle). At most one action per actor plays.
//!
//! ## Where the values live
//!
//! `Animation::channels` and the scene's own fields always hold what plays
//! now, whichever action it comes from. So the timeline, the graph editor,
//! exports, renders and every keying command work the same with or without
//! actors. Beside them:
//!
//! - an action keeps its own copy of each channel it changes ([`Held`]);
//! - [`Actors::parked`] keeps the scene-level keys an active action hides.
//!
//! `play.rs` keeps the two sides equal: `change` swaps what plays when the
//! active action changes, and `settle` (after every undo step) moves an edit
//! made while an action is active into that action. The setup value stays in
//! `AnimChannel::rest`, one per channel, shared by every action (AA-28).
use crate::anim_curve::{Curve, PlayAs};
use crate::animation::ChannelKey;
use crate::time_tick::Tick;
use crate::{Result, Scene};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub mod commands;
mod copies;
mod edits;
mod play;
mod poses;

pub use poses::{PoseChoice, PoseSource};

pub(crate) use play::{
    bring_in, change, follow_selection, keep_edits, let_go, plain_values, refresh, settle,
};

/// Longest actor or action name, bytes.
pub const MAX_NAME: usize = 256;

/// What an action holds for one channel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub enum Held {
    Keys(Curve),
    /// A value with no keys, this action's only (AA-24).
    Plain(f64),
}

impl Held {
    /// The keys, none for a plain value.
    pub fn curve(&self) -> Option<&Curve> {
        match self {
            Held::Keys(c) => Some(c),
            Held::Plain(_) => None,
        }
    }
}

/// One version of an actor's animation (AA-20). It holds only the channels
/// it changes; the rest shows the scene level, then the setup value.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Action {
    /// From the scene's id counter, so renames keep links.
    pub id: u64,
    pub name: String,
    #[serde(default, skip_serializing_if = "PlayAs::is_curve")]
    pub interpolation: PlayAs,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        with = "by_channel"
    )]
    pub values: BTreeMap<ChannelKey, Held>,
}

impl Action {
    fn new(id: u64, name: String) -> Self {
        Action {
            id,
            name,
            interpolation: PlayAs::Curve,
            values: BTreeMap::new(),
        }
    }
    /// The first and last key's times.
    pub fn key_range(&self) -> Option<(Tick, Tick)> {
        let curves = || self.values.values().filter_map(Held::curve);
        let first = curves()
            .filter_map(|c| c.keys.first())
            .map(|k| k.time)
            .min()?;
        let last = curves()
            .filter_map(|c| c.keys.last())
            .map(|k| k.time)
            .max()?;
        Some((first, last))
    }
}

/// One stored set of an actor's values (PO-01).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pose {
    /// From the scene's id counter, so renames keep links.
    pub id: u64,
    pub name: String,
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        with = "by_channel"
    )]
    pub values: BTreeMap<ChannelKey, f64>,
}

/// Items and single channels animated together (AA-01).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Actor {
    pub id: u64,
    pub name: String,
    /// Items whose every channel belongs to the actor.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub items: BTreeSet<u64>,
    /// Single channels (AA-08).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub channels: BTreeSet<ChannelKey>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<Action>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub poses: Vec<Pose>,
    /// The pose Set applies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_pose: Option<u64>,
}

impl Actor {
    pub fn has(&self, key: &ChannelKey) -> bool {
        self.items.contains(&key.item) || self.channels.contains(key)
    }
    pub fn action(&self, id: u64) -> Option<&Action> {
        self.actions.iter().find(|a| a.id == id)
    }
    pub fn active_action(&self) -> Option<&Action> {
        self.action(self.active?)
    }
    /// Whether an action or a pose holds something for item `id`: taking
    /// it out loses that, so AA-06 asks first.
    pub fn holds_values_of(&self, id: u64) -> bool {
        let actions = self.actions.iter().flat_map(|a| a.values.keys());
        let poses = self.poses.iter().flat_map(|p| p.values.keys());
        actions.chain(poses).any(|k| k.item == id)
    }
}

/// Every actor of a scene.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Actors {
    /// In the order they were made: for an item in two, the first wins
    /// (AA-09).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub list: Vec<Actor>,
    /// The actor the panel shows (AA-05).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<u64>,
    /// Scene-level keys hidden by an active action.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        with = "by_channel"
    )]
    pub parked: BTreeMap<ChannelKey, Curve>,
}

impl Actors {
    pub fn is_default(&self) -> bool {
        self.list.is_empty() && self.current.is_none() && self.parked.is_empty()
    }
    pub fn actor(&self, id: u64) -> Option<&Actor> {
        self.list.iter().find(|a| a.id == id)
    }
    fn actor_mut(&mut self, id: u64) -> Result<&mut Actor> {
        self.list
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or_else(|| format!("No actor {id}"))
    }
    pub fn current_actor(&self) -> Option<&Actor> {
        self.actor(self.current?)
    }
    /// The actor and action of action `id`.
    pub fn find_action(&self, id: u64) -> Option<(&Actor, &Action)> {
        self.list
            .iter()
            .find_map(|a| a.action(id).map(|action| (a, action)))
    }
    fn action_mut(&mut self, id: u64) -> Result<&mut Action> {
        self.list
            .iter_mut()
            .flat_map(|a| &mut a.actions)
            .find(|a| a.id == id)
            .ok_or_else(|| format!("No action {id}"))
    }
    /// Every curve kept beside `Animation::channels`.
    pub fn curves(&self) -> impl Iterator<Item = &Curve> {
        self.list
            .iter()
            .flat_map(|a| &a.actions)
            .flat_map(|a| a.values.values())
            .filter_map(Held::curve)
            .chain(self.parked.values())
    }

    /// The size of everything here but the keys, about (undo_memory).
    pub(crate) fn table_bytes(&self) -> usize {
        const ENTRY: usize = size_of::<ChannelKey>() + size_of::<Held>();
        let held = |a: &Action| size_of::<Action>() + a.values.len() * ENTRY;
        let one = |a: &Actor| {
            let members =
                a.items.len() * size_of::<u64>() + a.channels.len() * size_of::<ChannelKey>();
            let pose = |p: &Pose| size_of::<Pose>() + p.values.len() * ENTRY;
            size_of::<Actor>()
                + members
                + a.actions.iter().map(held).sum::<usize>()
                + a.poses.iter().map(pose).sum::<usize>()
        };
        self.list.iter().map(one).sum::<usize>() + self.parked.len() * ENTRY
    }

    /// Takes every channel `gone` names out of the actors.
    pub(crate) fn forget(&mut self, gone: impl Fn(&ChannelKey) -> bool) {
        for actor in &mut self.list {
            actor.channels.retain(|k| !gone(k));
            for action in &mut actor.actions {
                action.values.retain(|k, _| !gone(k));
            }
            for pose in &mut actor.poses {
                pose.values.retain(|k, _| !gone(k));
            }
        }
        self.parked.retain(|k, _| !gone(k));
    }

    /// Channel `old` of `item` is called `new` now.
    pub(crate) fn rename_channel(&mut self, item: u64, old: &str, new: &str) {
        let (old, new) = (ChannelKey::new(item, old), ChannelKey::new(item, new));
        for actor in &mut self.list {
            if actor.channels.remove(&old) {
                actor.channels.insert(new.clone());
            }
            for action in &mut actor.actions {
                if let Some(v) = action.values.remove(&old) {
                    action.values.insert(new.clone(), v);
                }
            }
            for pose in &mut actor.poses {
                if let Some(v) = pose.values.remove(&old) {
                    pose.values.insert(new.clone(), v);
                }
            }
        }
        if let Some(c) = self.parked.remove(&old) {
            self.parked.insert(new, c);
        }
    }

    /// What a damaged file could get wrong.
    pub fn validate(&self) -> Result<()> {
        let mut ids = BTreeSet::new();
        for actor in &self.list {
            let own = actor.actions.iter().map(|a| a.id);
            let poses = actor.poses.iter().map(|p| p.id);
            for id in std::iter::once(actor.id).chain(own).chain(poses) {
                if !ids.insert(id) {
                    return Err(format!("Two actors, actions or poses have the id {id}"));
                }
            }
            if actor.active.is_some_and(|id| actor.action(id).is_none()) {
                return Err(format!(
                    "Actor {} plays an action it doesn't have",
                    actor.name
                ));
            }
            if actor.active_pose.is_some_and(|id| actor.pose(id).is_none()) {
                return Err(format!("Actor {} has no such pose", actor.name));
            }
            let mut posed = actor.poses.iter().flat_map(|p| &p.values);
            if let Some((k, _)) = posed.find(|(_, v)| !v.is_finite()) {
                return Err(format!("Pose value of {} isn't a number", k.text()));
            }
            for (k, held) in actor.actions.iter().flat_map(|a| &a.values) {
                match held {
                    Held::Plain(v) if !v.is_finite() => {
                        return Err(format!(
                            "Channel {} has a value that isn't a number",
                            k.text()
                        ));
                    }
                    Held::Plain(_) => {}
                    Held::Keys(c) => crate::animation::check_curve(k, c)?,
                }
            }
        }
        for (k, c) in &self.parked {
            crate::animation::check_curve(k, c)?;
        }
        Ok(())
    }
}

/// Whether the scene holds actors, for its file version
/// (scene-features/actors.feature).
pub(crate) fn has_actors(scene: &Scene) -> bool {
    !scene.animation.actors.is_default()
}

/// Whether an actor holds poses (scene-features/poses.feature).
pub(crate) fn has_poses(scene: &Scene) -> bool {
    scene
        .animation
        .actors
        .list
        .iter()
        .any(|a| !a.poses.is_empty())
}

/// Saves a map by channel as a list (JSON keys are text).
mod by_channel {
    use super::ChannelKey;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;

    pub fn serialize<S: Serializer, V: Serialize>(
        map: &BTreeMap<ChannelKey, V>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        s.collect_seq(map)
    }
    pub fn deserialize<'de, D: Deserializer<'de>, V: Deserialize<'de>>(
        d: D,
    ) -> Result<BTreeMap<ChannelKey, V>, D::Error> {
        Ok(Vec::<(ChannelKey, V)>::deserialize(d)?
            .into_iter()
            .collect())
    }
}
