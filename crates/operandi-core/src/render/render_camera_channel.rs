//! The render camera as a channel of the Render item: `renderCamera` on
//! layer 0 (`layer:0:renderCamera`), so it holds keys, joins an actor's
//! actions and is carried by render passes like any other channel.
//!
//! Its value is the camera item's id, always stepped: a key is a cut. The
//! field (`Scene::render_camera`) holds the evaluated value.
//!
//! What decides the camera, strongest first:
//! 1. the entered shot's camera (`shots::Active::camera`), kept beside the
//!    channel, so entering and leaving a shot never changes keys, actions
//!    or passes;
//! 2. the value an active render pass stores;
//! 3. the keys, or the active action's value, at the current time;
//! 4. the camera chosen with Set as Render Camera, else the first camera.
use crate::animation::{self, ChannelKey};
use crate::channels::{Channel, ChannelType, ChannelValue, Target};
use crate::render_passes::{AddrTarget, ChannelAddr};
use crate::{Command, Result, Scene};

/// The channel's name on the Render item.
pub const NAME: &str = "renderCamera";
/// The Render item as a `Target::Layer` (see `RENDER_ITEM_KEY`).
pub const RENDER_LAYER: u64 = 0;

/// The channel as keys and actors name it.
pub fn key() -> ChannelKey {
    ChannelKey::layer(RENDER_LAYER, NAME)
}

/// The channel as pass groups name it.
pub fn addr() -> ChannelAddr {
    ChannelAddr::layer(RENDER_LAYER, NAME)
}

pub(crate) fn is_addr(a: &ChannelAddr) -> bool {
    a.target == AddrTarget::Layer(RENDER_LAYER) && a.name == NAME
}

fn has_cameras(scene: &Scene, target: Target) -> bool {
    target == Target::Layer(RENDER_LAYER) && scene.items.iter().any(|i| i.camera.is_some())
}

/// `item.channel renderCamera ... layer:0`: the camera in use, set the way
/// Set as Render Camera does.
pub static CHANNELS: &[Channel] = &[Channel {
    name: NAME,
    ty: ChannelType::ItemRef,
    applies: has_cameras,
    get: |s, _| s.render_camera().map(|id| ChannelValue::Item(Some(id))),
    set: |_, _, v| match v {
        ChannelValue::Item(Some(id)) => Ok(Command::SetRenderCamera(id)),
        _ => Err("Choose a camera".into()),
    },
}];

/// The channel's own value, whatever shot is entered. A camera that was
/// deleted keeps its id here; `Scene::render_camera` then falls back.
pub(crate) fn read(scene: &Scene) -> Option<f64> {
    let first = || scene.items.iter().find(|i| i.camera.is_some());
    let fallback = first()?.id;
    Some(scene.render_camera.unwrap_or(fallback) as f64)
}

/// Writes the channel's own value (posing and passes).
pub(crate) fn write(scene: &mut Scene, value: f64) -> Result<()> {
    if !value.is_finite() {
        return Err("Choose a camera".into());
    }
    // An id no camera has (an additive layer over another cut) is kept:
    // the scene then renders through its first camera.
    scene.render_camera = Some(value.round().max(0.) as u64);
    Ok(())
}

/// Whether an active pass stores the camera, so the keys don't show.
pub(crate) fn held_by_pass(scene: &Scene) -> bool {
    pass_value(scene).is_some()
}

fn pass_value(scene: &Scene) -> Option<&String> {
    let a = addr();
    let groups = scene.render_passes.groups.iter();
    groups
        .filter(|g| g.channels.contains(&a))
        .filter_map(|g| g.active_pass()?.values.get(&a))
        .next_back()
}

/// Whether an edit belongs to an active pass instead of the keys.
pub(crate) fn edits_go_to_pass(scene: &Scene) -> bool {
    let a = addr();
    let mut groups = scene.render_passes.groups.iter();
    groups.any(|g| g.active.is_some() && g.channels.contains(&a))
}

/// Whether the keys give the value shown now (nothing was edited).
pub(crate) fn shows_keys(scene: &Scene) -> bool {
    let keyed = scene.animation.channels.get(&key());
    keyed.is_some_and(|c| {
        !c.curve.is_empty() && read(scene) == Some(c.curve.value_at(scene.time.current))
    })
}

/// Puts the keyed (or action's) value back into the field, after a pass
/// that held the camera let go of it.
pub(crate) fn play(scene: &mut Scene) {
    let k = key();
    if scene.animation.channels.contains_key(&k) {
        let now = scene.time.current;
        let values = animation::pose_values(scene, now, |item| item == k.item);
        let ours = values.into_iter().filter(|(key, _)| *key == k).collect();
        animation::write_values(scene, ours);
    }
}

/// Whether the scene saves the render camera as more than one choice
/// (scene-features/render_camera_channel.feature).
pub(crate) fn has_render_camera_channel(scene: &Scene) -> bool {
    let (k, a) = (key(), addr());
    let anim = &scene.animation;
    let in_actor = |x: &crate::anim::actors::Actor| {
        x.channels.contains(&k)
            || x.actions.iter().any(|y| y.values.contains_key(&k))
            || x.poses.iter().any(|y| y.values.contains_key(&k))
    };
    anim.channels.contains_key(&k)
        || anim.locked.contains(&k)
        || anim.actors.parked.contains_key(&k)
        || anim.actors.list.iter().any(in_actor)
        || scene
            .shots
            .active
            .as_ref()
            .is_some_and(|x| x.camera.is_some())
        || (scene.render_passes.groups.iter()).any(|g| g.channels.contains(&a))
}
