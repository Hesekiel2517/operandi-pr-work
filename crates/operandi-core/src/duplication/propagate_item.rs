//! Propagate Item: a copy of the last-picked item at every other selected
//! item, with that item's position and rotation (the copy keeps its own
//! scale). Ported from the h3d_propagate_tools kit, version 2.1
//! (`propagate_item.py`, `propagate_item_then_group.py`,
//! `propagate_rig.py`), Copyright (c) 2025-2026 Dmytro Holub and 2026
//! Leonard Billeke, MIT (`LICENSES/MIT-h3d_propagate_tools.txt`). Only the
//! behaviour is taken; the kit's Modo calls are not.
//!
//! Rules (provisional, docs/questions/propagate-kit.md, PKT-Q01..Q03):
//! - The source is the last-picked item (or `item:`), the targets are the
//!   other selected items. Texture items and environments take no part.
//! - `mode:instance` (default): a mesh source gives Mesh Instances of the
//!   mesh it shows; any other source gives a plain copy, because only
//!   meshes can be instanced here. `mode:copy` (the kit's Propagate Rig
//!   (Clone)) copies the source with all its children.
//! - Each copy goes under the target's parent, right after the target in
//!   the Items list, named like Duplicate's copies.
//! - `group:true` (Propagate Item then Group) puts the copies under one new
//!   Group Locator, "<source> instances", in the source's parent, right
//!   after the source.
//! - The copies (or the Group Locator) end up selected. One undo step.
use crate::duplicate_items::{Ids, copy_descendants, copy_name, fresh, local_transform};
use crate::item_shear::own_axes;
use crate::{Command, Editor, Item, Result, Scene};
use glam::{DMat3, DMat4, DVec3};
use serde_json::{Map, Value};
use std::collections::BTreeSet;

type Args = Map<String, Value>;

/// The undo step names.
pub const PROPAGATE_ITEM: &str = "Propagate Item";
pub const PROPAGATE_GROUP: &str = "Propagate Item then Group";
pub const PROPAGATE_CLONE: &str = "Propagate Clone";

/// How each copy is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyMode {
    /// Mesh Instances of a mesh source, a plain copy of anything else.
    Instance,
    /// A full copy of the source and all its children.
    Copy,
}

/// Whether item `id` can be a source or a target: it has a place in the
/// scene the copies can take.
pub(crate) fn placeable(scene: &Scene, id: u64) -> bool {
    scene
        .item(id)
        .is_some_and(|i| !i.is_texture_item() && i.environment.is_none())
}

/// The world matrix with `target`'s position and turn and `source`'s own
/// scale (the kit matches position and rotation only). A mirrored source
/// keeps its mirror on X, where Duplicate keeps it too.
pub(crate) fn aligned_world(source: DMat4, target: DMat4) -> DMat4 {
    let linear = DMat3::from_mat4(source);
    let mut scale = DVec3::new(
        linear.x_axis.length(),
        linear.y_axis.length(),
        linear.z_axis.length(),
    );
    if linear.determinant() < 0. {
        scale.x = -scale.x;
    }
    let turn = own_axes(target);
    crate::item_shear::placed(turn * DMat3::from_diagonal(scale), target.w_axis.truncate())
}

/// The source and targets for a selection: `source` (default the
/// last-picked item) and every other selected item that can take a copy,
/// in pick order.
pub(crate) fn source_and_targets(scene: &Scene, source: Option<u64>) -> Result<(u64, Vec<u64>)> {
    let source = source
        .or(scene.selection.item)
        .ok_or("Select the target items, then the source last")?;
    if !placeable(scene, source) {
        return Err("The source must be an item with a place in the scene".into());
    }
    let targets: Vec<u64> = scene
        .picked_items()
        .into_iter()
        .filter(|&id| id != source && placeable(scene, id))
        .collect();
    if targets.is_empty() {
        return Err("Select the target items, then the source last".into());
    }
    Ok((source, targets))
}

/// Why Propagate Item can't run on the selection, if it can't (the
/// Duplicate tab greys its button with it, UIC-223).
pub fn check_selection(scene: &Scene) -> Result<()> {
    source_and_targets(scene, None).map(|_| ())
}

/// One copy of `source` at `target`: the new items (the copy first, then
/// any copied children). Nothing is added to the scene yet.
fn copy_at(
    scene: &Scene,
    source: u64,
    target: u64,
    mode: CopyMode,
    ids: &mut Ids,
    taken: &mut BTreeSet<String>,
) -> Result<Vec<Item>> {
    let item = scene.item(source).ok_or("Missing item")?;
    let target_item = scene.item(target).ok_or("Missing item")?;
    let instance_of = (mode == CopyMode::Instance && item.is_mesh())
        .then(|| crate::duplicate_items::shown_mesh_source(scene, source));
    let mut copy = fresh(item, ids.take()?, instance_of);
    if instance_of.is_none() {
        copy.instance_of = item.instance_of;
    }
    let parent_world = match target_item.parent {
        Some(p) => scene.world_matrix(p)?,
        None => DMat4::IDENTITY,
    };
    let world = aligned_world(scene.world_matrix(source)?, scene.world_matrix(target)?);
    copy.parent = target_item.parent;
    copy.transform = local_transform(parent_world, copy.primaries_world(parent_world, world)?)?;
    copy.name = copy_name(&item.name, taken);
    let new_id = copy.id;
    let mut out = vec![copy];
    if mode == CopyMode::Copy {
        out.extend(copy_descendants(scene, source, new_id, false, ids, taken)?);
    }
    Ok(out)
}

/// Propagate Item on `scene`: returns the new copies' ids (the roots, one
/// per target, in target order).
pub fn propagate(
    scene: &mut Scene,
    source: u64,
    targets: &[u64],
    mode: CopyMode,
    next_item_id: u64,
) -> Result<Vec<u64>> {
    let mut next = scene.clone();
    let mut ids = Ids::starting(next.next_id.max(next_item_id));
    let mut taken: BTreeSet<String> = next.items.iter().map(|i| i.name.clone()).collect();
    let mut roots = Vec::with_capacity(targets.len());
    for &target in targets {
        let made = copy_at(scene, source, target, mode, &mut ids, &mut taken)?;
        if next.items.len() + made.len() > crate::MAX_SCENE_ITEMS {
            return Err("Too many items".into());
        }
        let root = made[0].id;
        if mode == CopyMode::Copy {
            next.copy_hauls(source, root);
        }
        next.items.extend(made);
        next.place_after(target, root);
        roots.push(root);
    }
    next.next_id = ids.next();
    next.sync_instances(None);
    next.validate()?;
    *scene = next;
    Ok(roots)
}

/// Puts `copies` under a new Group Locator named "<source> instances", in
/// the source's parent and right after the source. Returns its id.
pub fn group_copies(scene: &mut Scene, source: u64, copies: &[u64]) -> Result<u64> {
    let item = scene.item(source).ok_or("Missing item")?;
    let name = format!("{} instances", item.name);
    let parent = item.parent;
    let group = scene.add_group_locator_named(Some(scene.free_name(&name)))?;
    scene.set_parent(group, parent, false)?;
    scene.place_after(source, group);
    for &id in copies {
        scene.set_parent(id, Some(group), true)?;
    }
    Ok(group)
}

fn mode_arg(a: &Args) -> Result<CopyMode> {
    match a.get("mode").and_then(Value::as_str).unwrap_or("instance") {
        "instance" => Ok(CopyMode::Instance),
        "copy" => Ok(CopyMode::Copy),
        _ => Err("mode is instance or copy".into()),
    }
}

/// `item.propagate [item:<source>] [mode:instance|copy] [group:true]`.
pub fn run(e: &mut Editor, _name: &str, a: &Args) -> Result<Option<Command>> {
    e.require_idle()?;
    let mode = mode_arg(a)?;
    let group = a.get("group").and_then(Value::as_bool).unwrap_or(false);
    let source = match a.get("item").filter(|v| !v.is_null()) {
        Some(v) => Some(crate::instance_source::id_of(v).ok_or("item is an item id")?),
        None => None,
    };
    let (source, targets) = source_and_targets(&e.scene, source)?;
    let before = e.scene.clone();
    let mut scene = e.scene.clone();
    let copies = propagate(&mut scene, source, &targets, mode, e.next_item_id)?;
    let label = if group {
        let g = group_copies(&mut scene, source, &copies)?;
        scene.select_item(Some(g));
        PROPAGATE_GROUP
    } else {
        scene.select_item(copies.first().copied());
        scene.selection.also = copies[1..].to_vec().into();
        if mode == CopyMode::Copy {
            PROPAGATE_CLONE
        } else {
            PROPAGATE_ITEM
        }
    };
    scene.validate()?;
    e.next_item_id = e.next_item_id.max(scene.next_id);
    e.scene = scene;
    e.record(label.into(), before);
    Ok(None)
}
