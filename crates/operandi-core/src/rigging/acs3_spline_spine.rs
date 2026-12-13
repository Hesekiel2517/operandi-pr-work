//! Auto Rig's spline spine, ACS3 port phase 2 step 2: the ACS3 Biped's
//! spine is driven by two controllers, Lower (at Vertebra 1) and Upper (at
//! the chest), and the vertebrae between them bend smoothly from one to
//! the other. Each vertebra and the chest keep a Tweak controller riding
//! on the spline (acs3_controllers.rs), which its joint follows.
//!
//! Adapted from Auto Character System 3 by Lukasz Pazera
//! (github.com/lukpazera/AutoCharacterSystem at 6805cdf6), Copyright (c)
//! 2024 Lukasz Pazera, MIT licence: LICENSES/MIT-AutoCharacterSystem.txt
//! (also in NOTICE). The set-up is the Spine module's rig in the Biped
//! preset (`Presets/Rigs/Biped.lxp`, the same as `Presets/Modules/Spine
//! Vert.lxp`; `modules/spine.py` adds and removes its serial vertebrae).
//! What comes from where, item by item:
//!
//! - Deformed points (`Vertebra<i>_Deform`, `Vertebra<i>UpVector`): one at
//!   each serial vertebra and one beside it on its X axis, moved by the
//!   Upper and Lower Item Influences (position only: `rotEnable` and
//!   `sclEnable` 0) in a normalizing folder. Each influence has a linear
//!   falloff (`decayMode smooth`) from its own end of the spine, Lower's at
//!   Vertebra 1 and Upper's at the chest, both over the distance between
//!   them (`FalloffRange`). The up points sit twice that far out
//!   (`UpVectorsDistance`, `mul 2`).
//! - Output chain (`Vertebra1Out`, `Vertebra<i>_Out`, `Chest_Out`):
//!   Vertebra 1's output sits on Lower; each later one at the tip of the
//!   vertebra before it, under its Tweak, so lengths hold (ACS3's stretch
//!   is off by default: `StretchAmount 0`). Each output aims its Z at the
//!   next deformed point, the last at Upper (`Chest_Deform` is Upper's
//!   own place), with its up point as the up vector (Direction
//!   Constraints, `axis z`). The chest output turns with Upper
//!   (`Chest_Deform.wrotMatrix` to `Chest_Out.wrotMatrix`).
//! - The Tweak controllers sit under the outputs; the bind joints follow
//!   them (`Vertebra<i>_Tweak (Ctrl).w*Matrix` to `(Bind).w*Matrix`).
//!
//! How it is built here: the influences become, for each deformed point,
//! a Position Constraint on two pins (one under Lower, one under Upper,
//! both at the point's rest place) weighted by the two falloffs; weights
//! are normalized, as ACS3's folder normalizes its influences. The output
//! aims are Direction Constraints whose offset keeps the joint's own rest
//! turn, so at rest nothing moves.
//!
//! PROVISIONAL (ACSF-Q09 in docs/SPECIFICATION_QUESTIONS.md): the smooth
//! falloff is taken as smoothstep (3t² − 2t³); the two influences' moves
//! are blended linearly (ACS3's folder blends by dual quaternions), which
//! differs only when Lower and Upper are turned a long way apart.
//! Stretch, Isolate Orientation and the Spine panel come with the
//! "stretch and panels" step.
use crate::acs3_biped;
use crate::acs3_controllers::{LOWER, UPPER, set_world};
use crate::character_rig::{Part, add_locator};
use crate::locator::LocatorKind;
use crate::rig::{Piece, clean};
use crate::scene::Scene;
use crate::{Result, character_rig::CharacterRig};
use glam::{DMat4, DQuat, DVec3, EulerRot};

/// The group the spine's own items live in, under the Controllers group.
pub const SPINE_GROUP: &str = "Spine_Rig";

/// The spine helper role for `piece` (`spine.C.<piece>`).
fn role(piece: &str) -> String {
    format!("spine.C.{piece}")
}

/// Smooth falloff (ACS3 `decayMode smooth`), 1 at the falloff's own end,
/// 0 at `range` along its axis; full before the start.
fn falloff(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    1. - t * t * (3. - 2. * t)
}

/// The Lower and Upper weights of rest point `p` on a spine running from
/// `low` (Vertebra 1) to `high` (the chest), normalized. Project onto
/// that guide axis so a horizontal or tilted spline uses the same falloff.
pub fn weights(low: DVec3, high: DVec3, p: DVec3) -> (f64, f64) {
    let axis = high - low;
    let range = axis.length();
    if range < 1e-12 {
        return (0.5, 0.5);
    }
    let t = (p - low).dot(axis) / (range * range);
    let (wl, wu) = (falloff(t), falloff(1. - t));
    let sum = wl + wu;
    if sum < 1e-12 {
        (0.5, 0.5)
    } else {
        (wl / sum, wu / sum)
    }
}

/// The rig's vertebra count with a spline spine, or None when it has no
/// Lower and Upper controllers yet.
fn spine_count(rig: &CharacterRig) -> Option<u32> {
    rig.controller(LOWER)?;
    rig.controller(UPPER)?;
    let n = rig.options.spine;
    (1..=n)
        .all(|i| rig.joint(&acs3_biped::vertebra_role(i)).is_some())
        .then_some(n)
        .filter(|n| *n >= 1)
}

/// Makes the spine's helper items and constraints, or moves the existing
/// ones onto the joints' rest places (keeping their ids), puts the
/// vertebra and chest Tweaks on the spline, and deletes helpers no
/// longer needed. Run by `acs3_controllers::build`, in Setup, while every
/// joint is at rest.
pub fn build(scene: &mut Scene, root: u64) -> Result<()> {
    let rig = scene.character_rig(root).ok_or("No such rig")?.clone();
    let Some(n) = spine_count(&rig) else {
        return clear(scene, root, &rig);
    };
    let ctrl = |r: &str| {
        rig.controller(r)
            .ok_or_else(|| format!("No {r} controller"))
    };
    let (lower, upper) = (ctrl(LOWER)?, ctrl(UPPER)?);
    let chest_role = role("chest");
    let chest_tweak = ctrl(&chest_role)?;
    let joint_rest = |r: &str| -> Result<DMat4> {
        let j = rig.joint(r).ok_or_else(|| format!("No {r} joint"))?;
        scene.world_matrix(j)
    };
    let frame = |m: DMat4| {
        let (_, q, t) = m.to_scale_rotation_translation();
        DMat4::from_rotation_translation(q.normalize(), t)
    };
    // Rest frames: vertebrae 1..=n, then the chest.
    let mut rest: Vec<DMat4> = Vec::new();
    for i in 1..=n {
        rest.push(frame(joint_rest(&acs3_biped::vertebra_role(i))?));
    }
    let chest = frame(joint_rest(&chest_role)?);
    let (low, high) = (rest[0].w_axis.truncate(), chest.w_axis.truncate());
    let up_distance = 2. * low.distance(high);
    let tweaks: Vec<u64> = (1..=n)
        .map(|i| ctrl(&acs3_biped::vertebra_role(i)))
        .collect::<Result<_>>()?;

    let mut made: Vec<Part> = Vec::new();
    let controllers_group = rig.controllers_group.ok_or("No Controllers group")?;
    let group = helper(
        scene,
        &rig,
        &mut made,
        "rig",
        SPINE_GROUP,
        Some(controllers_group),
        DMat4::IDENTITY,
    )?;

    // The output chain, each output under the previous Tweak, each Tweak
    // under its output (set in order, so every world is placed on a
    // parent already where it belongs).
    let mut outs = Vec::new();
    for i in 1..=n as usize {
        let parent = if i == 1 { lower } else { tweaks[i - 2] };
        let name = if i == 1 {
            "Spine_Vertebra1Out".to_string()
        } else {
            format!("Spine_Vertebra{i}_Out")
        };
        let out = helper(
            scene,
            &rig,
            &mut made,
            &format!("vertebra{i}Out"),
            &name,
            Some(parent),
            rest[i - 1],
        )?;
        on(scene, tweaks[i - 1], out, rest[i - 1])?;
        outs.push(out);
    }
    let chest_out = helper(
        scene,
        &rig,
        &mut made,
        "chestOut",
        "Spine_Chest_Out",
        Some(tweaks[n as usize - 1]),
        chest,
    )?;
    on(scene, chest_tweak, chest_out, chest)?;

    // Up points: Vertebra 1's rides on Lower; the others are deformed.
    let mut ups = Vec::new();
    let deformed = |scene: &mut Scene,
                    made: &mut Vec<Part>,
                    key: &str,
                    name: &str,
                    at: DVec3|
     -> Result<u64> {
        let place = DMat4::from_translation(at);
        let item = helper(scene, &rig, made, key, name, Some(group), place)?;
        let lo = helper(
            scene,
            &rig,
            made,
            &format!("{key}Low"),
            &format!("{name}_LowerPin"),
            Some(lower),
            place,
        )?;
        let hi = helper(
            scene,
            &rig,
            made,
            &format!("{key}Up"),
            &format!("{name}_UpperPin"),
            Some(upper),
            place,
        )?;
        let (wl, wu) = weights(low, high, at);
        let p = piece(scene, item, "position")?;
        p.targets = vec![lo, hi];
        p.set("weight.0", clean(wl))?;
        p.set("weight.1", clean(wu))?;
        Ok(item)
    };
    for i in 1..=n as usize {
        let m = rest[i - 1];
        let at = m.w_axis.truncate() + m.x_axis.truncate().normalize() * up_distance;
        let name = format!("Spine_Vertebra{i}UpVector");
        let up = if i == 1 {
            helper(
                scene,
                &rig,
                &mut made,
                "vertebra1UpVector",
                &name,
                Some(lower),
                DMat4::from_translation(at),
            )?
        } else {
            deformed(scene, &mut made, &format!("vertebra{i}UpVector"), &name, at)?
        };
        ups.push(up);
    }
    // Deformed points the outputs aim at: vertebrae 2..=n, then Upper.
    let mut aims = Vec::new();
    for i in 2..=n as usize {
        let at = rest[i - 1].w_axis.truncate();
        aims.push(deformed(
            scene,
            &mut made,
            &format!("vertebra{i}Deform"),
            &format!("Spine_Vertebra{i}_Deform"),
            at,
        )?);
    }
    aims.push(upper);

    // Each output aims its Z at the next point, its up point giving the
    // up direction; the offset keeps its rest turn.
    for i in 0..n as usize {
        let m = rest[i];
        let target = if i + 1 < n as usize {
            rest[i + 1].w_axis.truncate()
        } else {
            high
        };
        let up_at = m.w_axis.truncate() + m.x_axis.truncate().normalize() * up_distance;
        let p = piece(scene, outs[i], "direction")?;
        p.targets = vec![aims[i]];
        p.refs.clear();
        p.refs.insert("upItem".into(), ups[i]);
        p.set("axis", 2.)?;
        p.set("upAxis", -1.)?;
        let basis = crate::rig_eval::aim_rotation(
            target - m.w_axis.truncate(),
            up_at - m.w_axis.truncate(),
            p,
        )
        .unwrap_or(DQuat::IDENTITY);
        let (_, q, _) = m.to_scale_rotation_translation();
        set_rot_offset(p, basis.inverse() * q.normalize())?;
    }
    // The chest output turns with Upper.
    let (_, uq, _) = scene.world_matrix(upper)?.to_scale_rotation_translation();
    let (_, cq, _) = chest.to_scale_rotation_translation();
    let p = piece(scene, chest_out, "rotation")?;
    p.targets = vec![upper];
    set_rot_offset(p, uq.normalize().inverse() * cq.normalize())?;

    finish(scene, root, &rig, made)
}

/// Sets a piece's `offset.rot.` channels to `q` (XYZ radians).
fn set_rot_offset(p: &mut Piece, q: DQuat) -> Result<()> {
    let (x, y, z) = q.to_euler(EulerRot::XYZ);
    for (a, v) in ["X", "Y", "Z"].iter().zip([x, y, z]) {
        p.set(&format!("offset.rot.{a}"), clean(v))?;
    }
    Ok(())
}

/// Puts controller `id` under `parent` at world `world`.
fn on(scene: &mut Scene, id: u64, parent: u64, world: DMat4) -> Result<()> {
    if scene.item(id).and_then(|i| i.parent) != Some(parent) {
        scene.set_parent(id, Some(parent), true)?;
    }
    set_world(scene, id, world)
}

/// The helper with piece name `key` (role `spine.C.<key>`): the existing
/// one, re-parented and moved, or a new hidden-in-every-context locator.
fn helper(
    scene: &mut Scene,
    rig: &CharacterRig,
    made: &mut Vec<Part>,
    key: &str,
    name: &str,
    parent: Option<u64>,
    world: DMat4,
) -> Result<u64> {
    let r = role(key);
    let id = match rig
        .spine_rig
        .iter()
        .find(|p| p.role == r)
        .map(|p| p.item)
        .filter(|id| scene.item(*id).is_some())
    {
        Some(id) => {
            if scene.item(id).and_then(|i| i.parent) != parent {
                scene.set_parent(id, parent, true)?;
            }
            id
        }
        None => add_locator(
            scene,
            LocatorKind::Group,
            name,
            parent,
            world.w_axis.truncate(),
        )?,
    };
    set_world(scene, id, world)?;
    if let Some(item) = scene.item_mut(id)
        && item.name != name
    {
        item.name = name.into();
    }
    made.push(Part { role: r, item: id });
    Ok(id)
}

/// The piece of `kind` on `item` (made if it has none).
fn piece<'a>(scene: &'a mut Scene, item: u64, kind: &str) -> Result<&'a mut Piece> {
    let found = scene
        .animation
        .rig
        .pieces
        .iter()
        .position(|p| p.item == item && p.kind == kind);
    let at = match found {
        Some(i) => i,
        None => {
            if scene.next_id >= u64::MAX - 1 {
                return Err("Scene item/identity budget exhausted".into());
            }
            let id = scene.next_id;
            scene.next_id += 1;
            scene
                .animation
                .rig
                .pieces
                .push(Piece::new(id, kind, item, Vec::new()));
            scene.animation.rig.pieces.len() - 1
        }
    };
    Ok(&mut scene.animation.rig.pieces[at])
}

/// Deletes helpers not in `made` and records `made` on the rig.
fn finish(scene: &mut Scene, root: u64, rig: &CharacterRig, made: Vec<Part>) -> Result<()> {
    let stale: Vec<u64> = rig
        .spine_rig
        .iter()
        .filter(|p| !made.iter().any(|m| m.item == p.item))
        .map(|p| p.item)
        .filter(|id| scene.item(*id).is_some())
        .collect();
    if !stale.is_empty() {
        scene.delete_items(&stale, crate::item_delete::ChildrenOnDelete::MoveToRoot)?;
        scene
            .animation
            .rig
            .pieces
            .retain(|p| !stale.contains(&p.item));
    }
    scene.character_rig_mut(root).expect("checked").spine_rig = made;
    Ok(())
}

/// No spline spine (no Lower or Upper controller): its helpers go.
fn clear(scene: &mut Scene, root: u64, rig: &CharacterRig) -> Result<()> {
    finish(scene, root, rig, Vec::new())
}
