//! LXO import of channel sets (spec lxo-channel-sets-2026-12-05,
//! LCS-01..16) into Operandi's channel sets (BEHAVIOR-CHANNEL-PANEL), and of
//! key sets, which are written the same way (KYS-20).
//!
//! - A channel set is a `group` item tagged `GTYP=chanset` (LCS-01), a key
//!   set one tagged `GTYP=keyset`; other group kinds are left alone. Sets
//!   keep their file order (LCS-02) and their shown name (LCS-03).
//! - Each member is a `CLNK` on graph `chanGroups` from the set to a
//!   channel of another item (LCS-04), in the order of its position field
//!   (LCS-05). Position, rotation and scale channels sit on the item's
//!   transform items and map to their owner (LCS-07, through
//!   `anim_import::target`). Members Operandi has no channel for, repeats
//!   and references that don't resolve are dropped (LCS-07..09).
//! - Whole-item members (`itemGroups` LINKs, LCS-11) aren't channels and
//!   are skipped (LCS-Q03), but a key set holds them (KYS-01); empty sets import empty (LCS-10).
//! - The current set is the scene item's `currentGroups` link that points
//!   at a channel set (LCS-12); none such leaves no current set.
use super::Report;
use super::actor_import::{ITEM_GRAPH, member_id};
use super::anim_import::target;
use super::phase1::{ChannelLink, Extras, RawItem};
use super::render_camera_import;
use super::rig_import::Pieces;
use crate::Scene;
use crate::anim::key_sets::KeySet;
use crate::animation::{self, ChannelKey};
use crate::channel_sets::{ChannelSet, MAX_MEMBERS, MAX_NAME};
use std::collections::{BTreeMap, BTreeSet};

/// The graph channel-set members are linked on (LCS-04).
const MEMBER_GRAPH: &str = "chanGroups";
/// The scene item's link to the current group of each kind (LCS-12).
const CURRENT_GRAPH: &str = "currentGroups";

/// LCS-01, KYS-20: the `group` items whose `GTYP` tag is `kind`, in the
/// file's order (LCS-02; `items` is keyed by reference ID).
fn groups<'a>(items: &'a BTreeMap<u32, RawItem>, kind: &str) -> Vec<&'a RawItem> {
    let is_kind =
        |i: &&RawItem| i.kind == "group" && i.tags.get("GTYP").map(String::as_str) == Some(kind);
    let mut found: Vec<&RawItem> = items.values().filter(is_kind).collect();
    found.sort_by_key(|i| i.order);
    found
}

/// The set whose group the scene item's `currentGroups` link points at
/// (LCS-12), of the kind `sets` holds by reference ID.
fn current(items: &BTreeMap<u32, RawItem>, sets: &BTreeMap<u32, u64>) -> Option<u64> {
    let scene = items.values().find(|i| i.kind == "scene")?;
    let mut links = scene.links.iter().filter(|(g, _, _)| g == CURRENT_GRAPH);
    links.find_map(|(_, to, _)| sets.get(to).copied())
}

/// `name` cut to [`MAX_NAME`] bytes on a character boundary.
fn set_name(name: String) -> String {
    if name.len() <= MAX_NAME {
        return name;
    }
    let mut end = MAX_NAME;
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    name[..end].to_owned()
}

/// LCS-04/05/07..09: the set's member channels in set order, and how many
/// were dropped.
fn members(
    scene: &Scene,
    items: &BTreeMap<u32, RawItem>,
    raw: &RawItem,
    extras: &Extras,
    pieces: &Pieces,
) -> (Vec<ChannelKey>, usize) {
    let links = extras.clinks.iter();
    let mut ordered: Vec<&ChannelLink> = links
        .filter(|l| l.from == raw.id && l.graph == MEMBER_GRAPH)
        .collect();
    // A stable sort: ties (or a missing position) keep file order.
    ordered.sort_by_key(|l| l.order.unwrap_or(u32::MAX));
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let mut dropped = 0;
    for l in ordered {
        let key = render_camera_import::channel(items, l.to, &l.to_channel)
            .or_else(|| target(items, Some(pieces), l.to, &l.to_channel))
            .filter(|k| animation::read(scene, k).is_some());
        match key {
            Some(k) if out.len() < MAX_MEMBERS && seen.insert(k.clone()) => out.push(k),
            _ => dropped += 1,
        }
    }
    (out, dropped)
}

/// Reads the file's channel sets into `scene.animation.channel_sets` and
/// picks the current one.
pub(super) fn apply(
    scene: &mut Scene,
    items: &BTreeMap<u32, RawItem>,
    extras: &Extras,
    pieces: &Pieces,
    report: &mut Report,
) {
    let mut sets_by_modo = BTreeMap::new();
    let mut dropped = 0;
    let mut item_members = 0;
    for raw in groups(items, "chanset") {
        let (list, lost) = members(scene, items, raw, extras, pieces);
        dropped += lost;
        item_members += raw.links.iter().filter(|(g, _, _)| g == ITEM_GRAPH).count();
        let id = scene.next_id;
        scene.next_id += 1;
        scene.animation.channel_sets.push(ChannelSet {
            id,
            name: set_name(raw.label()),
            members: list,
        });
        sets_by_modo.insert(raw.id, id);
    }
    if sets_by_modo.is_empty() {
        return;
    }
    scene.animation.current_set = current(items, &sets_by_modo);
    report
        .notes
        .push(format!("{} channel sets imported", sets_by_modo.len()));
    if dropped > 0 {
        report.omissions.insert(
            "channel set members with no Operandi channel not imported".into(),
            dropped,
        );
    }
    if item_members > 0 {
        report.omissions.insert(
            "whole items in channel sets not imported (channel sets hold channels)".into(),
            item_members,
        );
    }
}

/// KYS-20: reads the file's key sets, and picks the current one.
pub(super) fn apply_key_sets(
    scene: &mut Scene,
    items: &BTreeMap<u32, RawItem>,
    extras: &Extras,
    pieces: &Pieces,
    report: &mut Report,
) {
    let mut sets_by_modo = BTreeMap::new();
    let mut dropped = 0;
    for raw in groups(items, "keyset") {
        let (channels, lost) = members(scene, items, raw, extras, pieces);
        dropped += lost;
        let mut whole = BTreeSet::new();
        for (_, to, _) in raw.links.iter().filter(|(g, _, _)| g == ITEM_GRAPH) {
            let member = items.get(to);
            match member.and_then(|m| member_id(scene, m, pieces)) {
                Some(id) if channels.len() + whole.len() < MAX_MEMBERS => {
                    whole.insert(id);
                }
                _ => dropped += 1,
            }
        }
        let id = scene.next_id;
        scene.next_id += 1;
        scene.animation.key_sets.push(KeySet {
            id,
            name: set_name(raw.label()),
            channels,
            items: whole,
        });
        sets_by_modo.insert(raw.id, id);
    }
    if sets_by_modo.is_empty() {
        return;
    }
    scene.animation.current_key_set = current(items, &sets_by_modo);
    report
        .notes
        .push(format!("{} key sets imported", sets_by_modo.len()));
    if dropped > 0 {
        report.omissions.insert(
            "key set members with no Operandi channel or item not imported".into(),
            dropped,
        );
    }
}
