//! LXO import of the render camera: the render item's `cameraIndex` onto
//! Operandi's `renderCamera` channel (`render/render_camera_channel.rs`).
//!
//! The index doesn't count the scene's cameras or the item list. It counts
//! the render item's own camera links (graph `shadeLoc`), in file order: a
//! camera joins them the first time it is made the render camera (measured
//! on six scenes made for this, RP-Q14). Operandi's channel holds the
//! camera item's id, so every index is looked up here, whether it is the
//! scene's own value, a key or what a pass or an action stores.
//!
//! An index with no link gives no camera. The value is then left out and
//! the scene renders through its first camera, as the reference did for
//! keys in a scene with no links.
use super::actions::{Layer, PLACEHOLDER};
use super::phase1::{Extras, RawItem, Value, number};
use crate::anim_curve::Curve;
use crate::animation::ChannelKey;
use crate::render_camera_channel::key;
use std::collections::BTreeMap;

/// The render item's kind, its camera channel and the links that counts.
const RENDER_ITEM: &str = "polyRender";
const CAMERA_INDEX: &str = "cameraIndex";
const CAMERA_GRAPH: &str = "shadeLoc";

fn render_item(items: &BTreeMap<u32, RawItem>) -> Option<&RawItem> {
    items.values().find(|i| i.kind == RENDER_ITEM)
}

/// The Operandi channel for file item `modo`'s `channel`, when that is the
/// render camera. Its values need [`value`] or [`curve`].
pub(super) fn channel(
    items: &BTreeMap<u32, RawItem>,
    modo: u32,
    channel: &str,
) -> Option<ChannelKey> {
    let render = channel == CAMERA_INDEX && items.get(&modo)?.kind == RENDER_ITEM;
    render.then(key)
}

/// The item id of the camera at `index` in the render item's links.
fn camera_at(items: &BTreeMap<u32, RawItem>, index: f64) -> Option<u64> {
    if index < 0. || index.fract() != 0. {
        return None;
    }
    let links = render_item(items)?.links.iter();
    links
        .filter(|(graph, _, _)| graph == CAMERA_GRAPH)
        .filter(|(_, to, _)| items.get(to).is_some_and(|i| i.kind == "camera"))
        .nth(index as usize)
        .map(|(_, to, _)| u64::from(*to) + 1)
}

/// `value` as `to` takes it: a camera's index becomes its item id, any
/// other channel's value stays. `None` for an index with no camera.
pub(super) fn value(items: &BTreeMap<u32, RawItem>, to: &ChannelKey, value: f64) -> Option<f64> {
    if *to != key() {
        return Some(value);
    }
    camera_at(items, value).map(|id| id as f64)
}

/// `curve` as `to` takes it, like [`value`]. Camera keys are cuts.
pub(super) fn curve(
    items: &BTreeMap<u32, RawItem>,
    to: &ChannelKey,
    mut curve: Curve,
) -> Option<Curve> {
    if *to != key() {
        return Some(curve);
    }
    curve.stepped = true;
    for k in &mut curve.keys {
        k.value = value(items, to, k.value)?;
    }
    Some(curve)
}

/// The scene's own render camera, with no pass, action or key: the scene
/// layer's index, else the setup's, else the render item's, else the first
/// link.
pub(super) fn base(items: &BTreeMap<u32, RawItem>, extras: &Extras) -> Option<u64> {
    let render = render_item(items)?;
    let stored = |layer: &Layer| {
        let record = layer.records.get(&render.id)?.get(CAMERA_INDEX)?;
        match record.value {
            Some(Value::Number(n)) if record.ty & PLACEHOLDER == 0 => Some(n),
            _ => None,
        }
    };
    let index = stored(&extras.actions.scene)
        .or_else(|| stored(&extras.actions.setup))
        .or_else(|| number(render, CAMERA_INDEX))
        .unwrap_or(0.);
    camera_at(items, index)
}
