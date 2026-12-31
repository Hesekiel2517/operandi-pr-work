//! Propagate Children: the last-picked item's children (with everything
//! under them) are copied under every other selected item, keeping their
//! local transforms, so each target gets the same set of parts in the same
//! places relative to itself. Mesh children become Mesh Instances.
//! Ported from the h3d_propagate_tools kit, version 2.1
//! (`propagate_children.py`), Copyright (c) 2025 Dmytro Holub, MIT
//! (`LICENSES/MIT-h3d_propagate_tools.txt`). Only the behaviour is taken.
//!
//! Rules (provisional, docs/questions/propagate-kit.md, PKT-Q04): refused when
//! the host has no children or nothing else is selected; a target inside
//! the host's own children is skipped (it would copy into itself). The
//! copied children end up selected. One undo step.
use crate::duplicate_items::{Ids, copy_descendants};
use crate::duplication::propagate_item::source_and_targets;
use crate::{Command, Editor, Result, Scene};
use serde_json::{Map, Value};
use std::collections::BTreeSet;

type Args = Map<String, Value>;

/// The undo step name.
pub const PROPAGATE_CHILDREN: &str = "Propagate Children";

/// Whether `id` is `ancestor` or under it.
fn inside(scene: &Scene, id: u64, ancestor: u64) -> bool {
    let mut at = Some(id);
    for _ in 0..=scene.items.len() {
        match at {
            Some(a) if a == ancestor => return true,
            Some(a) => at = scene.item(a).and_then(|i| i.parent),
            None => return false,
        }
    }
    false
}

/// Propagate Children on `scene`: returns the ids of the copied direct
/// children, target by target.
pub fn propagate_children(
    scene: &mut Scene,
    host: u64,
    targets: &[u64],
    next_item_id: u64,
) -> Result<Vec<u64>> {
    if !scene.items.iter().any(|i| i.parent == Some(host)) {
        return Err("The last-picked item has no children to propagate".into());
    }
    let targets: Vec<u64> = targets
        .iter()
        .copied()
        .filter(|&t| !inside(scene, t, host))
        .collect();
    if targets.is_empty() {
        return Err("Select the target items, then the item with children last".into());
    }
    let mut next = scene.clone();
    let mut ids = Ids::starting(next.next_id.max(next_item_id));
    let mut taken: BTreeSet<String> = next.items.iter().map(|i| i.name.clone()).collect();
    let mut tops = Vec::new();
    for target in targets {
        let made = copy_descendants(scene, host, target, true, &mut ids, &mut taken)?;
        if next.items.len() + made.len() > crate::MAX_SCENE_ITEMS {
            return Err("Too many items".into());
        }
        tops.extend(
            made.iter()
                .filter(|i| i.parent == Some(target))
                .map(|i| i.id),
        );
        // Right under the target in the Items list, in their own order.
        let mut after = target;
        let new: Vec<u64> = made.iter().map(|i| i.id).collect();
        next.items.extend(made);
        for id in new {
            next.place_after(after, id);
            after = id;
        }
    }
    next.next_id = ids.next();
    next.sync_instances(None);
    next.validate()?;
    *scene = next;
    Ok(tops)
}

/// `item.propagateChildren [item:<host>]`.
pub fn run(e: &mut Editor, _name: &str, a: &Args) -> Result<Option<Command>> {
    e.require_idle()?;
    let host = match a.get("item").filter(|v| !v.is_null()) {
        Some(v) => Some(crate::instance_source::id_of(v).ok_or("item is an item id")?),
        None => None,
    };
    let (host, targets) = source_and_targets(&e.scene, host)?;
    let before = e.scene.clone();
    let mut scene = e.scene.clone();
    let tops = propagate_children(&mut scene, host, &targets, e.next_item_id)?;
    scene.select_item(tops.first().copied());
    scene.selection.also = tops.iter().skip(1).copied().collect();
    e.next_item_id = e.next_item_id.max(scene.next_id);
    e.scene = scene;
    e.record(PROPAGATE_CHILDREN.into(), before);
    Ok(None)
}
