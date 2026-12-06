//! Isolate Orientation on the Auto Rig's panels (ACS3 port, leftovers
//! batch 1): the Spine, Neck, Head, Leg, Arm and finger panels'
//! `IsolateOrientation` channel lets that part keep its turn in the rig's
//! space instead of taking the turn of the part it hangs from (an arm
//! that stays level while the chest twists, say).
//!
//! Adapted from Auto Character System 3 by Lukasz Pazera
//! (github.com/lukpazera/AutoCharacterSystem at 6805cdf6), Copyright (c)
//! 2024 Lukasz Pazera, MIT licence: LICENSES/MIT-AutoCharacterSystem.txt
//! (also in NOTICE). From the Biped preset (`Presets/Rigs/Biped.lxp`):
//! each module's space locator (`SpineSpace`, `Leg_SpaceLocator`,
//! `Arm_SpaceLocator`, the neck's and fingers' `mixSpaces`) takes its
//! world rotation from a Matrix Blend between the module's `Main` (or
//! `Primary`) plug, which follows the socket it hangs from, and its
//! `RigSpace` plug, which follows the Base; the panel's
//! `IsolateOrientation` (0..1, default 0) is the blend.
//!
//! How it is built here: an Orientation Space piece (`orientSpace`) on the
//! module's first controller turns the space that controller's own
//! channels live in (its parent, or its Space Switcher's space) part way
//! to the rig root's turn, keeping the rest turn between them (so at rest
//! nothing moves). Its Influence is linked to the panel channel.
//!
//! PROVISIONAL (ACSF-Q48 in docs/SPECIFICATION_QUESTIONS.md): the parts
//! turn with the Base controller (`acs3_base.rs`; the rig root on a rig
//! built before it); the head's isolation works on its FK controller.
use crate::Result;
use crate::character_rig::CharacterRig;
use crate::rig::Piece;
use crate::rigging::acs3_links as links;
use crate::scene::Scene;
use glam::{DMat4, DQuat, EulerRot};

/// The kind name of the Orientation Space piece.
pub const KIND: &str = "orientSpace";

/// The panel channel (ACS3's name).
pub const CHANNEL: &str = "IsolateOrientation";

/// The Orientation Space piece's channels after `enable`.
pub const CHANNELS: [&str; 7] = [
    "influence",
    "offset.rot.X",
    "offset.rot.Y",
    "offset.rot.Z",
    "offset.pos.X",
    "offset.pos.Y",
    "offset.pos.Z",
];

/// An Orientation Space channel's default (Influence 0: the parent's turn).
pub fn default_value(name: &str) -> Option<f64> {
    match name {
        "influence" => Some(0.),
        n if n.starts_with("offset.rot.") || n.starts_with("offset.pos.") => Some(0.),
        _ => None,
    }
}

/// The panel channel.
pub fn channel() -> links::Channel {
    links::percent(CHANNEL, "Isolate Orientation", 0.)
}

fn rot(m: DMat4) -> DQuat {
    let (_, q, _) = m.to_scale_rotation_translation();
    q.normalize()
}

/// The space `space` (a controller's parent space) turned by Orientation
/// Space piece `p` towards its target's world `target`: the rotation goes
/// from the space's own to the target's times the rest offset, by
/// Influence. It turns about the pivot `offset.pos` (in the space: the
/// controller's rest place), so the controller stays where it hangs, as
/// ACS3's space locator sits at the module's root. A fixed matrix, so
/// moving or turning the controller through it lands exactly.
pub fn turn(p: &Piece, space: DMat4, target: DMat4) -> DMat4 {
    let influence = p.num("influence").clamp(0., 1.);
    if influence == 0. {
        return space;
    }
    let q = rot(space);
    let r = p.vec3("offset.rot.");
    let offset = DQuat::from_euler(EulerRot::XYZ, r.x, r.y, r.z);
    let to = (rot(target) * offset).normalize();
    // The shorter way round.
    let to = if q.dot(to) < 0. { -to } else { to };
    let world_delta = q.slerp(to, influence).normalize() * q.inverse();
    // The same turn in the space's own axes, about the pivot.
    let local_delta = (q.inverse() * world_delta * q).normalize();
    let pivot = p.vec3("offset.pos.");
    space
        * DMat4::from_translation(pivot)
        * DMat4::from_quat(local_delta)
        * DMat4::from_translation(-pivot)
}

/// `space` as the Orientation Space piece on `item` (if any, enabled)
/// turns it, reading item worlds through `look`.
pub fn apply(scene: &Scene, item: u64, space: DMat4, look: &dyn Fn(u64) -> DMat4) -> DMat4 {
    let Some(p) = scene
        .animation
        .rig
        .on(item)
        .find(|p| p.kind == KIND && p.flag("enable") && !p.is_missing())
    else {
        return space;
    };
    match p.targets.first() {
        Some(&t) => turn(p, space, look(t)),
        None => space,
    }
}

/// [`apply`] on the posed scene, for commands that work through a
/// controller's space: the piece's Influence as its link sets it now.
pub fn apply_posed(scene: &Scene, item: u64, space: DMat4) -> DMat4 {
    let Some(p) = scene
        .animation
        .rig
        .on(item)
        .find(|p| p.kind == KIND && p.flag("enable") && !p.is_missing())
    else {
        return space;
    };
    let Some(&target) = p.targets.first() else {
        return space;
    };
    let result = crate::rig_eval::evaluate(scene);
    let influence = result
        .driven
        .iter()
        .rev()
        .find(|(k, _)| k.item == p.id && k.channel == "influence")
        .map_or_else(|| p.num("influence"), |(_, v)| *v);
    let mut now = p.clone();
    if now.set("influence", influence).is_err() {
        return space;
    }
    let target = result
        .world
        .get(&target)
        .copied()
        .unwrap_or_else(|| scene.world_matrix(target).unwrap_or(DMat4::IDENTITY));
    turn(&now, space, target)
}

/// The modules with Isolate Orientation and the controller each one's
/// isolation sits on: `(panel module, panel side token, controller role)`.
fn sites(rig: &CharacterRig) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = Vec::new();
    let mut push = |m: &str, s: &str, role: String| {
        if rig.controller(&role).is_some() {
            out.push((m.into(), s.into(), role));
        }
    };
    push("spine", "C", crate::acs3_controllers::LOWER.into());
    push("spine", "C", crate::acs3_controllers::UPPER.into());
    push("neck", "C", "neck.C.seg1".into());
    push("head", "C", "head.C.base".into());
    for s in ["L", "R"] {
        push("leg", s, format!("leg.{s}.thigh"));
        push("arm", s, format!("arm.{s}.arm"));
        for f in crate::rigging::acs3_panels::FINGERS {
            push(f, s, format!("{f}.{s}.seg1"));
        }
    }
    out
}

/// Makes the Orientation Space pieces of rig `root`, each linked to its
/// panel's Isolate Orientation. Wiring carries `tag` (the panels' tag, so
/// a panel rebuild clears and remakes it). The rest offset is measured
/// from the scene as it is (the rig at rest).
pub fn build(scene: &mut Scene, root: u64, rig: &CharacterRig, tag: &str) -> Result<()> {
    // At rest (the scene's own worlds), whatever the pose: Build Skeleton
    // measures rest offsets. Space switchers are on Default here.
    let world = |s: &Scene, id: u64| s.world_matrix(id).unwrap_or(DMat4::IDENTITY);
    // The Base (ACS3's rig space), or the rig root on a rig without one.
    let base = crate::rigging::acs3_base::rig_space(scene, root);
    for (module, side, role) in sites(rig) {
        let Some(ctrl) = rig.controller(&role) else {
            continue;
        };
        let Some(panel) = rig.controller(&format!("{module}.{side}.panel")) else {
            continue;
        };
        let space = scene
            .item(ctrl)
            .and_then(|i| i.parent)
            .map_or(DMat4::IDENTITY, |p| world(scene, p));
        let offset = rot(world(scene, base)).inverse() * rot(space);
        let (x, y, z) = offset.to_euler(EulerRot::XYZ);
        let pivot = scene
            .item(ctrl)
            .map_or(glam::DVec3::ZERO, |i| i.transform.translation);
        let id = links::new_id(scene)?;
        let mut p = Piece::new(id, KIND, ctrl, vec![base]);
        p.set("influence", 0.)?;
        for (name, v) in [
            ("offset.rot.X", x),
            ("offset.rot.Y", y),
            ("offset.rot.Z", z),
            ("offset.pos.X", pivot.x),
            ("offset.pos.Y", pivot.y),
            ("offset.pos.Z", pivot.z),
        ] {
            p.set(name, crate::rig::clean(v))?;
        }
        p.names.insert("acs3".into(), tag.into());
        scene.animation.rig.pieces.push(p);
        links::link(scene, tag, (panel, CHANNEL), (id, "influence"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    #[test]
    fn the_pivot_stays_where_it_was() {
        let mut p = Piece::new(1, KIND, 2, vec![3]);
        p.set("influence", 1.).unwrap();
        p.set("offset.pos.Y", 2.).unwrap();
        let space = DMat4::from_rotation_translation(DQuat::from_rotation_z(0.8), DVec3::X);
        let pivot = space.transform_point3(DVec3::Y * 2.);
        let turned = turn(&p, space, DMat4::IDENTITY);
        assert!((turned.transform_point3(DVec3::Y * 2.) - pivot).length() < 1e-12);
        assert!(rot(turned).angle_between(DQuat::IDENTITY) < 1e-9);
    }

    #[test]
    fn influence_turns_the_space_towards_the_target_keeping_its_place() {
        let mut p = Piece::new(1, KIND, 2, vec![3]);
        let space = DMat4::from_rotation_translation(DQuat::from_rotation_z(0.8), DVec3::X);
        assert_eq!(turn(&p, space, DMat4::IDENTITY), space);
        p.set("influence", 1.).unwrap();
        let (_, q, t) = turn(&p, space, DMat4::IDENTITY).to_scale_rotation_translation();
        // Pivot 0: the space's own centre stays put.
        assert!((t - DVec3::X).length() < 1e-12);
        assert!(q.angle_between(DQuat::IDENTITY) < 1e-9);
        p.set("influence", 0.5).unwrap();
        let (_, q, _) = turn(&p, space, DMat4::IDENTITY).to_scale_rotation_translation();
        assert!(q.angle_between(DQuat::from_rotation_z(0.4)) < 1e-9);
    }
}
