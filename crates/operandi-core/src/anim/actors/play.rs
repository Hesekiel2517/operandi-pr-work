//! What plays: puts the active actions' values into the scene, and moves
//! edits of what plays back into the action they belong to (actors/mod.rs).
use super::{Actor, Actors, Held};
use crate::anim_curve::{Curve, PlayAs};
use crate::animation::{self, AnimChannel, ChannelKey};
use crate::{Result, Scene, Shared};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// One channel an active action holds: which action, and what it holds.
#[derive(Clone, PartialEq)]
struct Playing {
    action: u64,
    interpolation: PlayAs,
    held: Held,
}

impl Actors {
    /// Every channel an active action holds. The actor made first wins
    /// (AA-09).
    fn playing(&self) -> BTreeMap<ChannelKey, Playing> {
        let mut out = BTreeMap::new();
        for action in self.list.iter().filter_map(|a| a.active_action()) {
            for (key, held) in &action.values {
                out.entry(key.clone()).or_insert_with(|| Playing {
                    action: action.id,
                    interpolation: action.interpolation,
                    held: held.clone(),
                });
            }
        }
        out
    }

    /// The action a first edit of `key` goes into: the active one of its
    /// own actor (AA-12), the current actor when it is in several (AA-09).
    /// `None`: the scene level.
    fn destination(&self, key: &ChannelKey) -> Option<u64> {
        let current = self.current_actor().into_iter();
        let mut actors = current.chain(&self.list);
        actors.find(|a| a.has(key))?.active
    }
}

/// The plain values active actions hold (AA-24), by channel: posing writes
/// them beside the keyed channels.
pub(crate) fn plain_values(
    animation: &Shared<crate::animation::Animation>,
) -> Arc<Vec<(ChannelKey, f64)>> {
    struct PlainValues(Arc<Vec<(ChannelKey, f64)>>);
    animation
        .derived(|a| {
            let plain = |(key, p): (ChannelKey, Playing)| match p.held {
                Held::Plain(v) => Some((key, v)),
                Held::Keys(_) => None,
            };
            PlainValues(Arc::new(
                a.actors.playing().into_iter().filter_map(plain).collect(),
            ))
        })
        .0
        .clone()
}

/// Runs `edit` on the actors and swaps what plays to match. Only channels
/// whose source changed are touched, so an unkeyed edit elsewhere stays.
pub(crate) fn change<R>(
    scene: &mut Scene,
    edit: impl FnOnce(&mut Actors) -> Result<R>,
) -> Result<R> {
    let before = scene.animation.actors.playing();
    let result = edit(&mut scene.animation.actors)?;
    let after = scene.animation.actors.playing();
    let keys: BTreeSet<&ChannelKey> = before.keys().chain(after.keys()).collect();
    for key in keys {
        match (before.get(key), after.get(key)) {
            (Some(a), Some(b)) if a == b => {}
            (was, Some(now)) => put(scene, key, was.is_some(), now),
            (_, None) => take_out(scene, key),
        }
    }
    Ok(result)
}

/// Adds actors read from another program's file and plays their active
/// actions.
pub(crate) fn bring_in(scene: &mut Scene, actors: Vec<Actor>, current: Option<u64>) {
    let added = change(scene, |now| {
        now.list.extend(actors);
        now.current = current;
        Ok(())
    });
    debug_assert!(added.is_ok(), "adding actors can't fail");
}

/// Takes `key` out of the action that plays it; false when none does.
pub(crate) fn let_go(scene: &mut Scene, key: &ChannelKey) -> Result<bool> {
    let playing = scene.animation.actors.playing();
    let Some(action) = playing.get(key).map(|p| p.action) else {
        return Ok(false);
    };
    change(scene, |actors| {
        actors.action_mut(action)?.values.remove(key);
        Ok(true)
    })
}

/// AA-26: an actor is about to leave its action, so the edits it holds
/// that aren't keyed yet become keys at the current time, in the action
/// they were made in.
pub(crate) fn keep_edits(scene: &mut Scene, actor: u64) {
    if scene.animation.setup {
        return;
    }
    let Some(actor) = scene.animation.actors.actor(actor) else {
        return;
    };
    let ours = |k: &ChannelKey| {
        // What a link or an active pass sets is not an edit.
        actor.has(k)
            && crate::rig::driven_by(scene, k.item, &k.channel).is_none()
            && !in_active_pass(scene, k)
    };
    let edited: Vec<(ChannelKey, f64)> = animation::pending(scene)
        .into_iter()
        .filter(ours)
        .filter_map(|k| animation::read(scene, &k).map(|v| (k, v)))
        .collect();
    if edited.is_empty() {
        return;
    }
    let before = scene.clone();
    let now = scene.time.current;
    for (key, value) in edited {
        if let Some(c) = scene.animation.channels.get_mut(&key) {
            c.curve.set(now, value);
        }
    }
    settle(scene, &before);
}

/// `now` plays on `key`; the scene level's keys are parked unless another
/// action already hid them.
fn put(scene: &mut Scene, key: &ChannelKey, was_playing: bool, now: &Playing) {
    let shown = animation::read(scene, key);
    let live = scene.animation.channels.get(key);
    let rest = live.map(|c| c.rest).or(shown).unwrap_or(0.);
    if !was_playing && let Some(curve) = live.map(|c| c.curve.clone()) {
        scene.animation.actors.parked.insert(key.clone(), curve);
    }
    let channel = AnimChannel {
        curve: live_curve(now),
        rest,
    };
    scene.animation.channels.insert(key.clone(), channel);
    show(scene, key, &now.held);
}

/// The curve that plays for `now`: empty for a plain value.
fn live_curve(now: &Playing) -> Curve {
    let mut curve = now.held.curve().cloned().unwrap_or_default();
    curve.play_as = now.interpolation;
    curve
}

/// No action holds `key` any more: the scene level shows again (AA-25).
fn take_out(scene: &mut Scene, key: &ChannelKey) {
    let Some(live) = scene.animation.channels.remove(key) else {
        return;
    };
    let rest = live.rest;
    let held = match scene.animation.actors.parked.remove(key) {
        Some(curve) => {
            let held = match curve.is_empty() {
                true => Held::Plain(rest),
                false => Held::Keys(curve.clone()),
            };
            let channel = AnimChannel { curve, rest };
            scene.animation.channels.insert(key.clone(), channel);
            held
        }
        None => Held::Plain(rest),
    };
    show(scene, key, &held);
}

/// Writes what `held` gives now into the channel's field.
fn show(scene: &mut Scene, key: &ChannelKey, held: &Held) {
    let live = scene.animation.channels.get(key);
    let value = match (held, live) {
        (_, Some(c)) if scene.animation.setup => c.rest,
        (Held::Keys(_), Some(c)) => c.curve.value_at(scene.time.current),
        (Held::Keys(c), None) => c.value_at(scene.time.current),
        (Held::Plain(v), _) => *v,
    };
    // A channel whose item went away has no field to write.
    let _ = animation::write(scene, key, value);
}

/// A scene just read from a file: what plays follows the actions.
pub(crate) fn refresh(scene: &mut Scene) {
    if scene.animation.actors.list.is_empty() {
        return;
    }
    for (key, now) in scene.animation.actors.playing() {
        let curve = live_curve(&now);
        if let Some(c) = scene.animation.channels.get_mut(&key) {
            c.curve = curve;
        } else if let Some(rest) = animation::read(scene, &key) {
            let channel = AnimChannel { curve, rest };
            scene.animation.channels.insert(key, channel);
        }
    }
}

/// After every undo step: edits of what plays go into their action, items
/// that are gone leave their actors, and selecting an actor's item makes
/// that actor current.
pub(crate) fn settle(scene: &mut Scene, before: &Scene) {
    if scene.animation.actors.list.is_empty() {
        return;
    }
    // A step that changed the actors has already swapped what plays.
    let switched = scene.animation.actors != before.animation.actors;
    forget_gone(scene);
    follow_selection(scene, &before.selected_items());
    let playing = scene.animation.actors.playing();
    for (key, was) in &playing {
        settle_held(scene, before, key, was);
    }
    if !switched {
        for (key, held) in first_edits(scene, before, &playing) {
            take_in(scene, before, key, held);
        }
    }
}

/// Items that no longer exist leave their actors, with their values.
fn forget_gone(scene: &mut Scene) {
    let actors = &scene.animation.actors;
    let members = actors.list.iter().flat_map(|a| {
        let held = a.actions.iter().flat_map(|x| x.values.keys());
        let posed = a.poses.iter().flat_map(|p| p.values.keys());
        let single = a.channels.iter().chain(held).chain(posed).map(|k| k.item);
        a.items.iter().copied().chain(single)
    });
    let gone: BTreeSet<u64> = members
        .collect::<BTreeSet<u64>>()
        .into_iter()
        .filter(|id| !scene.owns_channels(*id))
        .collect();
    if gone.is_empty() {
        return;
    }
    let actors = &mut scene.animation.actors;
    actors.forget(|k| gone.contains(&k.item));
    for actor in &mut actors.list {
        actor.items.retain(|id| !gone.contains(id));
    }
}

/// AA-04, AA-10: the item selected last brings its actor, unless it is in
/// the current one. An item in no actor leaves the current actor alone.
pub(crate) fn follow_selection(scene: &mut Scene, was: &[u64]) {
    let actors = &scene.animation.actors;
    let Some(id) = scene.selection.item.filter(|id| !was.contains(id)) else {
        return;
    };
    let has = |a: &&Actor| a.items.contains(&id) || a.channels.iter().any(|k| k.item == id);
    let mut holding = actors.current_actor().into_iter().chain(&actors.list);
    let next = holding.find(has).map(|a| a.id);
    if next.is_some() && next != actors.current {
        scene.animation.actors.current = next;
    }
}

fn same_curve(a: &Curve, b: &Curve) -> bool {
    a.with_play_as(PlayAs::Curve) == b.with_play_as(PlayAs::Curve)
}

/// Whether an active render pass sets `key`: its value is the pass's.
fn in_active_pass(scene: &Scene, key: &ChannelKey) -> bool {
    let text = key.text();
    let groups = &scene.render_passes.groups;
    let mut active = groups.iter().filter(|g| g.active.is_some());
    active.any(|g| g.channels.iter().any(|c| c.text() == text))
}

/// An edit of a channel an active action already holds goes into it.
fn settle_held(scene: &mut Scene, before: &Scene, key: &ChannelKey, was: &Playing) {
    let live = scene.animation.channels.get(key);
    let keyed = live.filter(|c| !c.curve.is_empty());
    let held = match (keyed, &was.held) {
        (Some(c), Held::Keys(old)) if same_curve(&c.curve, old) => return,
        (Some(c), _) => Held::Keys(c.curve.with_play_as(PlayAs::Curve)),
        (None, Held::Plain(old)) => {
            // Setup mode shows and edits the setup value only (AA-28).
            let not_ours = scene.animation.setup || in_active_pass(scene, key);
            let shown = animation::read(scene, key).filter(|_| !not_ours);
            let value = shown.unwrap_or(*old);
            if value == *old && live.is_some() {
                return;
            }
            Held::Plain(value)
        }
        // Its last key went: the value it shows stays, as at scene level.
        (None, Held::Keys(_)) => match animation::read(scene, key) {
            Some(v) => Held::Plain(v),
            None => return,
        },
    };
    take_in_to(
        scene,
        before,
        key.clone(),
        held,
        was.action,
        was.interpolation,
    );
}

/// The first edit of channels no active action holds yet (AA-23, AA-24).
fn first_edits(
    scene: &Scene,
    before: &Scene,
    playing: &BTreeMap<ChannelKey, Playing>,
) -> Vec<(ChannelKey, Held)> {
    let actors = &scene.animation.actors;
    let active = || actors.list.iter().filter(|a| a.active.is_some());
    if active().next().is_none() {
        return Vec::new();
    }
    let wanted = |k: &ChannelKey| actors.destination(k).is_some() && !playing.contains_key(k);
    let mut out = keyed_edits(scene, before, wanted);
    if scene.animation.setup {
        return out;
    }
    let changed: BTreeSet<u64> = if rig_same(scene, before) {
        scene
            .items_changed_from(before)
            .map(|(_, i, _)| i.id)
            .collect()
    } else {
        active().flat_map(|a| a.items.iter().copied()).collect()
    };
    let members: BTreeSet<u64> = active().flat_map(|a| a.items.iter().copied()).collect();
    let whole = members.intersection(&changed).flat_map(|&id| {
        let names = animation::keyable_channels(scene, id);
        names.into_iter().map(move |n| ChannelKey::new(id, &n))
    });
    let done: BTreeSet<ChannelKey> = out.iter().map(|(k, _)| k.clone()).collect();
    let keys: BTreeSet<ChannelKey> = whole
        .chain(active().flat_map(|a| a.channels.iter().cloned()))
        .collect();
    for key in keys {
        let skip = !wanted(&key) || done.contains(&key) || scene.animation.is_animated(&key);
        if skip {
            continue;
        }
        if let (Some(was), Some(now)) =
            (animation::read(before, &key), animation::read(scene, &key))
            && was != now
            && !in_active_pass(scene, &key)
        {
            out.push((key, Held::Plain(now)));
        }
    }
    out
}

/// Whether the rig (user channels, pieces) is untouched since `before`.
fn rig_same(scene: &Scene, before: &Scene) -> bool {
    Shared::same(&scene.animation, &before.animation) || scene.animation.rig == before.animation.rig
}

/// The channels `wanted` names whose keys this step changed.
fn keyed_edits(
    scene: &Scene,
    before: &Scene,
    wanted: impl Fn(&ChannelKey) -> bool,
) -> Vec<(ChannelKey, Held)> {
    if Shared::same(&scene.animation, &before.animation) {
        return Vec::new();
    }
    let none = Curve::default();
    let (now, was) = (&scene.animation.channels, &before.animation.channels);
    let keys: BTreeSet<&ChannelKey> = now.keys().chain(was.keys()).filter(|k| wanted(k)).collect();
    let mut out = Vec::new();
    for key in keys {
        let new = now.get(key).map_or(&none, |c| &c.curve);
        let old = was.get(key).map_or(&none, |c| &c.curve);
        // A channel that is new in this step (an import, a new user
        // channel) wasn't edited: it stays at scene level.
        if same_curve(new, old) || animation::read(before, key).is_none() {
            continue;
        }
        if !new.is_empty() {
            out.push((key.clone(), Held::Keys(new.clone())));
        } else if let Some(v) = animation::read(scene, key) {
            out.push((key.clone(), Held::Plain(v)));
        }
    }
    out
}

/// A channel's first edit in an action: the scene level keeps what it had.
fn take_in(scene: &mut Scene, before: &Scene, key: ChannelKey, held: Held) {
    let actors = &scene.animation.actors;
    let Some(id) = actors.destination(&key) else {
        return;
    };
    let interpolation = actors
        .find_action(id)
        .map_or(PlayAs::Curve, |(_, a)| a.interpolation);
    if let Some(c) = before.animation.channels.get(&key) {
        let curve = c.curve.clone();
        scene.animation.actors.parked.insert(key.clone(), curve);
    }
    take_in_to(scene, before, key, held, id, interpolation);
}

/// Stores `held` in action `id` and leaves it playing.
fn take_in_to(
    scene: &mut Scene,
    before: &Scene,
    key: ChannelKey,
    held: Held,
    id: u64,
    interpolation: PlayAs,
) {
    // The setup value outlives the keys: an edit that removed them, or made
    // the first one, doesn't change it.
    let known = before.animation.channels.get(&key).map(|c| c.rest);
    let live = scene.animation.channels.get(&key).map(|c| c.rest);
    let rest = match scene.animation.setup {
        true => live.or(known),
        false => known.or(live),
    };
    let rest = rest.or_else(|| animation::read(before, &key)).unwrap_or(0.);
    let now = Playing {
        action: id,
        interpolation,
        held,
    };
    let channel = AnimChannel {
        curve: live_curve(&now),
        rest,
    };
    scene.animation.channels.insert(key.clone(), channel);
    if let Ok(action) = scene.animation.actors.action_mut(id) {
        action.values.insert(key, now.held);
    }
}
