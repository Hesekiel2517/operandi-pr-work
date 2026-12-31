//! A Mesh Stack step's own on/off switch (its eye, MO-12) as a channel of
//! its mesh, `op<id>.enabled`, so links, modifiers and keys can turn a step
//! on and off as they drive its values (meshop_channels.rs).
//!
//! It is a switch like the ones among a step's values: 1 is on, 0 is off,
//! and a number that drives it counts as on from 0.5. It is the step's own
//! switch and nothing else: an unplugged step, or one past the end of the
//! stack, still doesn't run. A step with a value of its own called
//! `enabled` (a Python Mesh Op's channel) keeps that name for its value.
use super::meshop_channels;
use super::stack_values::{channel, split};
use crate::animation::ChannelKey;
use crate::render::render_passes::{AddrTarget, ChannelAddr};
use crate::{Editor, Scene};
use std::collections::{BTreeMap, BTreeSet};

/// The switch's name among a step's values.
pub const SWITCH: &str = "enabled";

/// Why a step whose switch something drives can't be turned on or off by
/// hand.
pub const DRIVEN: &str = "A link or modifier drives this step's switch. Remove its wire to turn the step on or off yourself";

/// Whether channel `name` of `item` is a step's own switch.
pub fn is_switch(scene: &Scene, item: u64, name: &str) -> bool {
    split(name).is_some_and(|(_, key)| key == SWITCH)
        && meshop_channels::own_switch(scene, item, name)
}

/// Whether a link or modifier drives the switch of step `op`.
pub fn is_driven(scene: &Scene, item: u64, op: u64) -> bool {
    let name = channel(op, SWITCH);
    crate::rig::driven_by(scene, item, &name).is_some() && is_switch(scene, item, &name)
}

/// The steps of `item` whose switch something drives, each with whether it
/// is on now. Posed once for the whole stack, and not at all when nothing
/// drives a switch there.
pub fn driven_steps(e: &Editor, item: u64) -> BTreeMap<u64, bool> {
    let ops: BTreeSet<u64> = (e.scene.animation.rig.on(item))
        .filter(|p| p.flag("enable"))
        .filter_map(|p| p.names.get("driven"))
        .filter(|name| is_switch(&e.scene, item, name))
        .filter_map(|name| split(name).map(|(op, _)| op))
        .collect();
    if ops.is_empty() {
        return BTreeMap::new();
    }
    let posed = e.posed();
    let on = |op: u64| meshop_channels::read(&posed, item, &channel(op, SWITCH)).flatten();
    (ops.into_iter())
        .filter_map(|op| on(op).map(|v| (op, v >= 0.5)))
        .collect()
}

/// Whether the scene saves a step's switch as a channel: keyed, wired or
/// shown as a port (scene-features/step_switch_channel.feature).
pub(crate) fn has_switch_channels(scene: &Scene) -> bool {
    let anim = &scene.animation;
    let is = |k: &ChannelKey| is_switch(scene, k.item, &k.channel);
    let in_actor = |a: &crate::anim::actors::Actor| {
        a.channels.iter().any(is)
            || a.actions.iter().any(|x| x.maps().any(|m| m.keys().any(is)))
            || a.poses.iter().any(|p| p.values.keys().any(is))
    };
    let on_piece = |p: &crate::rig::Piece| {
        let named = |item: u64, name: &str| {
            let name = p.names.get(name);
            name.is_some_and(|c| is_switch(scene, item, c))
        };
        named(p.item, "driven")
            || p.targets.first().is_some_and(|&i| named(i, "driver"))
            || crate::rig::modifier_inputs(p).iter().any(|(_, k)| is(k))
    };
    let in_pass =
        |a: &ChannelAddr| matches!(a.target, AddrTarget::Item(id) if is_switch(scene, id, &a.name));
    anim.channels.keys().any(is)
        || (scene.render_passes.groups.iter()).any(|g| g.channels.iter().any(in_pass))
        || anim.locked.iter().any(is)
        || anim.actors.parked.keys().any(is)
        || anim.actors.list.iter().any(in_actor)
        || anim.rig.pieces.iter().any(on_piece)
        || anim.rig.node_maps.iter().any(|m| {
            let mut ports = m.inputs.iter().chain(&m.outputs);
            ports.any(|c| is_switch(scene, m.item, c))
        })
}
