//! Replace with Instance: every other selected item is swapped for a Mesh
//! Instance of the last-picked mesh, which takes the item's name, place in
//! the Items list, parent, children and whole world transform (position,
//! rotation and scale). Ported from the h3d_propagate_tools kit, version
//! 2.1 (`replace_with_instance.py`), Copyright (c) 2025 Dmytro Holub, MIT
//! (`LICENSES/MIT-h3d_propagate_tools.txt`). Only the behaviour is taken.
//!
//! Rules (provisional, docs/questions/propagate-kit.md, PKT-Q05):
//! - The source must be a mesh; an instance stands for its own source.
//! - Group Locators are left alone (the kit skips them as targets), and so
//!   is anything Propagate can't place, an ancestor of the source (its
//!   children would have to go with it) and an instance of the source
//!   already.
//! - The replaced items' children move to the new instance and keep their
//!   world placement. The new instances end up selected. One undo step.
use crate::duplicate_items::{Ids, fresh, local_transform};
use crate::duplication::propagate_item::{placeable, source_and_targets};
use crate::item_delete::ChildrenOnDelete;
use crate::{Command, Editor, Result, Scene};
use glam::DMat4;
use serde_json::{Map, Value};

type Args = Map<String, Value>;

/// The undo step name.
pub const REPLACE_WITH_INSTANCE: &str = "Replace with Instance";

/// Whether `ancestor` is above `id` in the hierarchy.
fn is_ancestor(scene: &Scene, ancestor: u64, id: u64) -> bool {
    let mut at = scene.item(id).and_then(|i| i.parent);
    for _ in 0..scene.items.len() {
        match at {
            Some(a) if a == ancestor => return true,
            Some(a) => at = scene.item(a).and_then(|i| i.parent),
            None => return false,
        }
    }
    false
}

/// The items that will be replaced, and the mesh their instances show.
pub fn plan(scene: &Scene, source: u64, picked: &[u64]) -> Result<(u64, Vec<u64>)> {
    let item = scene.item(source).ok_or("Missing item")?;
    if !item.is_mesh() {
        return Err("The last-picked item must be a mesh".into());
    }
    let shown = crate::duplicate_items::shown_mesh_source(scene, source);
    let targets: Vec<u64> = picked
        .iter()
        .copied()
        .filter(|&id| {
            id != source
                && id != shown
                && placeable(scene, id)
                && scene.item(id).is_some_and(|i| !i.is_group_locator())
                && !is_ancestor(scene, id, source)
                && scene.instance_source(id) != Some(shown)
        })
        .collect();
    if targets.is_empty() {
        return Err("Select the items to replace, then the mesh last".into());
    }
    Ok((shown, targets))
}

/// Why Replace with Instance can't run on the selection, if it can't (the
/// Duplicate tab greys its button with it, UIC-223).
pub fn check_selection(scene: &Scene) -> Result<()> {
    let (source, picked) = source_and_targets(scene, None)?;
    plan(scene, source, &picked).map(|_| ())
}

/// Replace with Instance on `scene`: returns the new instances' ids, in
/// target order.
pub fn replace(
    scene: &mut Scene,
    shown: u64,
    targets: &[u64],
    next_item_id: u64,
) -> Result<Vec<u64>> {
    let mut next = scene.clone();
    let mut ids = Ids::starting(next.next_id.max(next_item_id));
    let source = next.item(shown).ok_or("Missing item")?.clone();
    let mut made = Vec::with_capacity(targets.len());
    for &target in targets {
        let old = next.item(target).ok_or("Missing item")?.clone();
        let world = next.world_matrix(target)?;
        let parent_world = match old.parent {
            Some(p) => next.world_matrix(p)?,
            None => DMat4::IDENTITY,
        };
        let mut copy = fresh(&source, ids.take()?, Some(shown));
        copy.parent = old.parent;
        copy.transform = local_transform(parent_world, copy.primaries_world(parent_world, world)?)?;
        copy.name = old.name.clone();
        copy.visible = old.visible;
        let id = copy.id;
        next.items.push(copy);
        next.place_after(target, id);
        let children: Vec<u64> = next
            .items
            .iter()
            .filter(|i| i.parent == Some(target))
            .map(|i| i.id)
            .collect();
        for child in children {
            next.set_parent(child, Some(id), true)?;
        }
        next.delete_items(&[target], ChildrenOnDelete::MoveToRoot)?;
        made.push(id);
    }
    next.next_id = ids.next();
    next.sync_instances(None);
    next.validate()?;
    *scene = next;
    Ok(made)
}

/// `item.replaceWithInstance [item:<mesh>]`.
pub fn run(e: &mut Editor, _name: &str, a: &Args) -> Result<Option<Command>> {
    e.require_idle()?;
    let source = match a.get("item").filter(|v| !v.is_null()) {
        Some(v) => Some(crate::instance_source::id_of(v).ok_or("item is an item id")?),
        None => None,
    };
    let (source, picked) = source_and_targets(&e.scene, source)?;
    let (shown, targets) = plan(&e.scene, source, &picked)?;
    let before = e.scene.clone();
    let mut scene = e.scene.clone();
    let made = replace(&mut scene, shown, &targets, e.next_item_id)?;
    scene.select_item(made.first().copied());
    scene.selection.also = made.iter().skip(1).copied().collect();
    e.next_item_id = e.next_item_id.max(scene.next_id);
    e.scene = scene;
    e.record(REPLACE_WITH_INSTANCE.into(), before);
    Ok(None)
}
