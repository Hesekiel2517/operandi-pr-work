//! Auto Rig space switching, ACS3 port phase 2 step 6: a controller's
//! Animation Space is Fixed (it follows its parent controller) or Dynamic
//! (a Space Switcher picks what it follows: World, its Default parent, or
//! any parent the animator adds), and a switch keeps the controller where
//! it is, so the hand can follow the body, then a cup, without popping
//! (ACS-53).
//!
//! Adapted from Auto Character System 3 by Lukasz Pazera
//! (github.com/lukpazera/AutoCharacterSystem at 6805cdf6), Copyright (c)
//! 2024 Lukasz Pazera, MIT licence: LICENSES/MIT-AutoCharacterSystem.txt
//! (also in NOTICE). What comes from where:
//!
//! - Fixed / Dynamic per controller, and Dynamic adding a compensated
//!   dynamic parent whose first parent is the controller's own parent
//!   (its Default space): `rs/controller_dyna_space_op.py`
//!   (`setAnimationSpaceToDynamic`, `add`), `rs/item_features/controller.py`
//!   (Fixed removes the whole setup).
//! - The parent list World, Default, then added parents; switching
//!   compensated; Add Parent adds the next selected item and switches to
//!   it; Remove Parent removes the current one but never World or
//!   Default: `servers/rs_cmd_controller_dynaSpaceUtil.py`
//!   (`rs.ctrl.setDynaParent`, `rs.ctrl.addParent`, `rs.ctrl.removeParent`)
//!   and `modox/dyna_parent.py` (removing a parent drops the keys that
//!   chose it and renumbers the later ones).
//! - Change Default Space replaces the setup with one whose Default is the
//!   picked item: `servers/rs_cmd_controller_changeDefaultDynaSpace.py`.
//! - Animated space keys the switcher at frame 0, and turning it off drops
//!   its animation and resets its channels:
//!   `servers/rs_cmd_controller_setAnimSpaceEnvelope.py`,
//!   `controller_dyna_space_op.animatedDynamicSpace`.
//! - Which controllers start Dynamic: the Biped preset's
//!   `rsacAnimationSpace` (`Presets/Rigs/Biped.lxp`): the IK hands, the
//!   reverse feet (RevHeel), the arm and leg pole vectors, the Base and
//!   the head's aim target (leftovers batch 2b).
//!
//! The switcher is Operandi's own Dynamic Parent piece (RG-20..23,
//! rig_commands.rs): parent 0 is World, target `i` is parent `i + 1`.
//! Build Skeleton is the rig's setup: it puts every switcher back on
//! Default with the offset that keeps the controller where the build put
//! it.
//!
//! DECIDED (ACSF-Q16, Jason 2026-12-02): unlike ACS3, which only
//! switches a space that is Animated, a space that isn't animated switches
//! too (one choice for the whole shot); an Animated one keys every switch.
use crate::animation::{self, AnimChannel, ChannelKey};
use crate::character_rig::CharacterRig;
use crate::rig::{Piece, clean};
use crate::rig_commands::evaluated_world;
use crate::scene::Scene;
use crate::time_tick::Tick;
use crate::{Result, acs3_links as links};
use glam::DMat4;

/// The pieces (with their side) whose controllers start Dynamic.
const STARTS_DYNAMIC: [(&str, &str); 6] = [
    ("arm", "ikHand"),
    ("arm", "pole"),
    ("base", "main"),
    ("head", "target"),
    ("leg", "ikHeel"),
    ("leg", "pole"),
];

/// The switcher's parent value for World.
pub const WORLD: usize = 0;
/// The switcher's parent value for the Default space.
pub const DEFAULT: usize = 1;

/// Every channel a switch keys: the parent choice and the offset that
/// keeps the controller in place (ACS3 keys the same ten).
fn channels() -> Vec<String> {
    let mut out = vec!["parent".to_owned()];
    for group in ["offset.pos.", "offset.rot.", "offset.scl."] {
        for axis in ["X", "Y", "Z"] {
            out.push(format!("{group}{axis}"));
        }
    }
    out
}

/// Whether the controller of `role` starts with a Dynamic space.
pub fn starts_dynamic(role: &str) -> bool {
    let mut parts = role.split('.');
    let (module, _, piece) = (parts.next(), parts.next(), parts.next());
    STARTS_DYNAMIC
        .iter()
        .any(|(m, p)| module == Some(m) && piece == Some(p))
}

/// The Space Switcher on controller `ctrl`, if its space is Dynamic.
pub fn switcher(scene: &Scene, ctrl: u64) -> Option<&Piece> {
    scene
        .animation
        .rig
        .on(ctrl)
        .find(|p| p.kind == "dynamicParent")
}

fn switcher_id(scene: &Scene, ctrl: u64) -> Result<u64> {
    switcher(scene, ctrl).map(|p| p.id).ok_or_else(|| {
        format!(
            "{}'s space is Fixed; make it Dynamic first",
            name(scene, ctrl)
        )
    })
}

fn name(scene: &Scene, id: u64) -> String {
    scene
        .item(id)
        .map_or_else(|| format!("item {id}"), |i| i.name.clone())
}

/// Whether the switcher's choice is animated (has keys).
pub fn is_animated(scene: &Scene, piece: u64) -> bool {
    scene
        .animation
        .channels
        .get(&ChannelKey::new(piece, "parent"))
        .is_some_and(|c| !c.curve.is_empty())
}

/// The posed world of space `index` of switcher `p` (World is identity).
fn space_world(scene: &Scene, p: &Piece, index: usize) -> DMat4 {
    match index {
        WORLD => DMat4::IDENTITY,
        n => p
            .targets
            .get(n - 1)
            .map_or(DMat4::IDENTITY, |&t| evaluated_world(scene, t)),
    }
}

/// The posed space `ctrl`'s own transform lives in: its switcher's parent
/// and offset when Dynamic, else its parent's posed world.
pub fn parent_space(scene: &Scene, ctrl: u64) -> DMat4 {
    let space = if let Some(p) = switcher(scene, ctrl).filter(|p| p.flag("enable")) {
        let index = p.num("parent").round() as usize;
        space_world(scene, p, index) * p.offset_matrix()
    } else {
        scene
            .item(ctrl)
            .and_then(|i| i.parent)
            .map_or(DMat4::IDENTITY, |p| evaluated_world(scene, p))
    };
    // Isolate Orientation turns that space (acs3_isolate.rs).
    crate::rigging::acs3_isolate::apply_posed(scene, ctrl, space)
}

/// Puts controller `id` at posed world `world` through whatever space it
/// follows now (IK/FK matching with a hand on World, say).
pub(crate) fn set_world_posed(scene: &mut Scene, id: u64, world: DMat4) -> Result<()> {
    let local = parent_space(scene, id).inverse() * world;
    let (_, q, t) = local.to_scale_rotation_translation();
    let item = scene.item_mut(id).ok_or_else(|| format!("No item {id}"))?;
    item.transform.translation = t.map(clean);
    item.transform.rotation = item.transform.angles_for(q.normalize()).map(clean);
    Ok(())
}

/// Makes `ctrl`'s space Dynamic: a switcher whose Default is its parent,
/// on Default, so nothing moves. Keeps one that is there.
pub fn make_dynamic(scene: &mut Scene, root: u64, ctrl: u64) -> Result<u64> {
    if let Some(p) = switcher(scene, ctrl) {
        return Ok(p.id);
    }
    let parent = scene.item(ctrl).and_then(|i| i.parent).ok_or_else(|| {
        format!(
            "{} has no parent to be its Default space",
            name(scene, ctrl)
        )
    })?;
    let id = links::new_id(scene)?;
    let mut p = Piece::new(id, "dynamicParent", ctrl, vec![parent]);
    p.set("parent", DEFAULT as f64)?;
    p.names.insert("acs3".into(), links::tag("spaces", root));
    // Parent space comes before the controller's constraints (RG-01).
    let pieces = &mut scene.animation.rig.pieces;
    let at = pieces
        .iter()
        .position(|q| q.item == ctrl)
        .unwrap_or(pieces.len());
    pieces.insert(at, p);
    Ok(id)
}

/// Makes `ctrl`'s space Fixed: its switcher and the switcher's animation
/// go (ACS3 removes the whole setup), and the controller stays where it
/// is, now under its parent alone.
pub fn make_fixed(scene: &mut Scene, ctrl: u64) -> Result<()> {
    let Some(piece) = switcher(scene, ctrl).map(|p| p.id) else {
        return Ok(());
    };
    let before = evaluated_world(scene, ctrl);
    remove_switcher(scene, piece);
    set_world_posed(scene, ctrl, before)
}

fn remove_switcher(scene: &mut Scene, piece: u64) {
    scene.animation.rig.pieces.retain(|p| p.id != piece);
    scene.animation.channels.retain(|k, _| k.item != piece);
    scene.animation.shadows.retain(|k, _| k.item != piece);
}

/// Keys every switcher channel of `piece` at `t`, stepped (a switch is a
/// jump, never a blend).
fn key_all(scene: &mut Scene, piece: u64, t: Tick) {
    for n in channels() {
        let key = ChannelKey::new(piece, &n);
        let Some(v) = animation::read(scene, &key) else {
            continue;
        };
        let c = scene
            .animation
            .channels
            .entry(key)
            .or_insert_with(|| AnimChannel {
                curve: Default::default(),
                rest: v,
            });
        c.curve.set(t, v);
        c.curve.stepped = true;
    }
}

/// Sets the switcher to space `index`, with the offset that keeps the
/// controller where it is; keyed at `t` when its space is animated.
pub fn switch(scene: &mut Scene, ctrl: u64, index: usize, t: Tick) -> Result<()> {
    let piece = switcher_id(scene, ctrl)?;
    let p = scene.animation.rig.piece(piece).expect("found");
    if index > p.targets.len() {
        return Err(format!(
            "{} has spaces 0 (World) to {}",
            name(scene, ctrl),
            p.targets.len()
        ));
    }
    let before = evaluated_world(scene, ctrl);
    let local = scene.local_matrix(scene.item(ctrl).ok_or("No controller")?);
    let p = scene.animation.rig.piece_mut(piece).expect("found");
    p.set("parent", index as f64)?;
    let p = p.clone();
    let offset = space_world(scene, &p, index).inverse() * before * local.inverse();
    scene
        .animation
        .rig
        .piece_mut(piece)
        .expect("found")
        .set_offset_matrix(offset);
    if is_animated(scene, piece) {
        key_all(scene, piece, t);
    }
    Ok(())
}

/// Adds `parent` to `ctrl`'s spaces and switches to it (ACS3 Add
/// Parent); a parent it has already is just switched to.
pub fn add_parent(scene: &mut Scene, ctrl: u64, parent: u64, t: Tick) -> Result<()> {
    if parent == ctrl {
        return Err("A controller can't be its own space".into());
    }
    if scene.item(parent).is_none() {
        return Err(format!("No item {parent}"));
    }
    let piece = switcher_id(scene, ctrl)?;
    let p = scene.animation.rig.piece_mut(piece).expect("found");
    let index = match p.targets.iter().position(|&x| x == parent) {
        Some(i) => i + 1,
        None => {
            p.targets.push(parent);
            p.targets.len()
        }
    };
    if let Some(message) = crate::rig_eval::would_loop(scene) {
        return Err(message);
    }
    switch(scene, ctrl, index, t)
}

/// Removes the space `ctrl` follows now (never World or Default): keys
/// that chose it go, later choices renumber (ACS3 Remove Parent). An
/// unanimated space goes back to Default first, without moving.
pub fn remove_current(scene: &mut Scene, ctrl: u64, t: Tick) -> Result<()> {
    let piece = switcher_id(scene, ctrl)?;
    let index = scene
        .animation
        .rig
        .piece(piece)
        .expect("found")
        .num("parent")
        .round() as usize;
    if index <= DEFAULT {
        return Err("World and Default spaces stay; switch to an added space to remove it".into());
    }
    if is_animated(scene, piece) {
        drop_keys_choosing(scene, piece, index);
    }
    if !is_animated(scene, piece) {
        switch(scene, ctrl, DEFAULT, t)?;
    }
    let p = scene.animation.rig.piece_mut(piece).expect("found");
    p.targets.remove(index - 1);
    if p.num("parent").round() as usize >= index {
        let now = p.num("parent") - 1.;
        p.set("parent", now.max(DEFAULT as f64))?;
    }
    if is_animated(scene, piece) {
        animation::repose(scene);
    }
    Ok(())
}

/// Deletes the switcher keys at every time its choice is `index` and
/// renumbers later parents down one.
fn drop_keys_choosing(scene: &mut Scene, piece: u64, index: usize) {
    let chooses = |v: f64| v.round() as usize == index;
    let times: Vec<Tick> = scene
        .animation
        .channels
        .get(&ChannelKey::new(piece, "parent"))
        .map(|c| {
            c.curve
                .keys
                .iter()
                .filter(|k| chooses(k.value))
                .map(|k| k.time)
                .collect()
        })
        .unwrap_or_default();
    for n in channels() {
        if let Some(c) = scene
            .animation
            .channels
            .get_mut(&ChannelKey::new(piece, &n))
        {
            for &t in &times {
                c.curve.remove(t);
            }
        }
    }
    if let Some(c) = scene
        .animation
        .channels
        .get_mut(&ChannelKey::new(piece, "parent"))
    {
        for k in &mut c.curve.keys {
            if k.value.round() as usize > index {
                k.value -= 1.;
            }
        }
    }
    // A channel left with no keys isn't animated any more.
    scene
        .animation
        .channels
        .retain(|k, c| k.item != piece || !c.curve.is_empty());
}

/// Makes `parent` the Default space of `ctrl` (ACS3 Change Default
/// Space): the switcher is made again with `parent` as its only parent,
/// on Default, and the controller doesn't move.
pub fn set_default(scene: &mut Scene, root: u64, ctrl: u64, parent: u64) -> Result<()> {
    if parent == ctrl {
        return Err("A controller can't be its own space".into());
    }
    if scene.item(parent).is_none() {
        return Err(format!("No item {parent}"));
    }
    let before = evaluated_world(scene, ctrl);
    if let Some(old) = switcher(scene, ctrl).map(|p| p.id) {
        remove_switcher(scene, old);
    }
    let piece = make_dynamic(scene, root, ctrl)?;
    scene.animation.rig.piece_mut(piece).expect("made").targets = vec![parent];
    if let Some(message) = crate::rig_eval::would_loop(scene) {
        return Err(message);
    }
    let local = scene.local_matrix(scene.item(ctrl).ok_or("No controller")?);
    let offset = evaluated_world(scene, parent).inverse() * before * local.inverse();
    scene
        .animation
        .rig
        .piece_mut(piece)
        .expect("made")
        .set_offset_matrix(offset);
    Ok(())
}

/// Turns the space's animation on (the switcher keyed at frame 0, so a
/// later switch keeps what came before it) or off (its keys go and its
/// channels go back to their setup values).
pub fn set_animated(scene: &mut Scene, ctrl: u64, on: bool) -> Result<()> {
    let piece = switcher_id(scene, ctrl)?;
    if on {
        if !is_animated(scene, piece) {
            key_all(scene, piece, Tick::ZERO);
        }
        return Ok(());
    }
    let rests: Vec<(String, f64)> = channels()
        .into_iter()
        .filter_map(|n| {
            let rest = scene
                .animation
                .channels
                .get(&ChannelKey::new(piece, &n))?
                .rest;
            Some((n, rest))
        })
        .collect();
    scene.animation.channels.retain(|k, _| k.item != piece);
    let p = scene.animation.rig.piece_mut(piece).expect("found");
    for (n, v) in rests {
        p.set(&n, v)?;
    }
    Ok(())
}

/// Build Skeleton's part (after every controller is placed): controllers
/// new since `before` that start Dynamic get their switcher, then
/// `reset`.
pub fn build(scene: &mut Scene, root: u64, before: &[String]) -> Result<()> {
    let rig = scene.character_rig(root).ok_or("No such rig")?.clone();
    for part in &rig.controllers {
        if starts_dynamic(&part.role) && !before.contains(&part.role) {
            make_dynamic(scene, root, part.item)?;
        }
    }
    reset(scene, root)
}

/// Every switcher of the rig back on Default, with the offset that puts
/// its controller where its parent says (the setup value, also when
/// keyed). Build Skeleton runs it first too, so placing controllers never
/// reads a space an animator switched.
pub fn reset(scene: &mut Scene, root: u64) -> Result<()> {
    let rig = scene.character_rig(root).ok_or("No such rig")?.clone();
    for part in &rig.controllers {
        let Some(p) = switcher(scene, part.item).cloned() else {
            continue;
        };
        let parent = scene
            .item(part.item)
            .and_then(|i| i.parent)
            .map_or(DMat4::IDENTITY, |q| evaluated_world(scene, q));
        // Default · O = the parent the build placed it under.
        let offset = space_world(scene, &p, DEFAULT).inverse() * parent;
        let q = scene.animation.rig.piece_mut(p.id).expect("found");
        q.set("parent", DEFAULT as f64)?;
        q.set_offset_matrix(offset);
        let setup: Vec<(String, f64)> = channels()
            .into_iter()
            .map(|n| (n.clone(), q.num(&n)))
            .collect();
        for (n, v) in setup {
            if let Some(c) = scene.animation.channels.get_mut(&ChannelKey::new(p.id, &n)) {
                c.rest = v;
            }
        }
    }
    Ok(())
}

/// The spaces of every Dynamic controller, for `operandi.acs.query`.
pub fn query(scene: &Scene, rig: &CharacterRig) -> Vec<serde_json::Value> {
    rig.controllers
        .iter()
        .filter_map(|part| {
            let p = switcher(scene, part.item)?;
            let mut spaces = vec![serde_json::json!({"index": WORLD, "name": "World"})];
            for (i, &t) in p.targets.iter().enumerate() {
                let label = if i == 0 {
                    "Default".to_owned()
                } else {
                    name(scene, t)
                };
                spaces.push(serde_json::json!({"index": i + 1, "name": label, "item": t}));
            }
            let index = p.num("parent").round() as usize;
            Some(serde_json::json!({
                "role": part.role,
                "controller": part.item,
                "switcher": p.id,
                "space": index,
                "spaceName": spaces.get(index).map(|s| s["name"].clone()),
                "spaces": spaces,
                "animated": is_animated(scene, p.id),
            }))
        })
        .collect()
}
