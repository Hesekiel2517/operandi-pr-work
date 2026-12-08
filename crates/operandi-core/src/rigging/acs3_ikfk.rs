//! Auto Rig IK/FK switch and match, ACS3 port phase 2 step 4: each arm
//! and leg of an ACS3 Biped switches between IK and FK, and the switch
//! matches the controllers it turns on to the pose the limb has, so the
//! limb doesn't jump (ACS3's IK/FK Switcher with matching on).
//!
//! Adapted from Auto Character System 3 by Lukasz Pazera
//! (github.com/lukpazera/AutoCharacterSystem at 6805cdf6), Copyright (c)
//! 2024 Lukasz Pazera, MIT licence: LICENSES/MIT-AutoCharacterSystem.txt
//! (also in NOTICE). From `rs/ikfk.py` (the switcher and its matching):
//! switching to FK first copies the IK
//! chain's pose onto the FK controllers; switching to IK first puts the IK
//! goal at the FK chain's end (the foot through its reverse foot) and the
//! pole on the side the middle joint bends to. In the Animate context only
//! the active mode's controllers show (the preset's controller sets per
//! mode).
//!
//! The switch is the limb's IK amount (acs3_ik.rs): the two-bone IK's
//! Blend and the end controller's Rotation constraint Influence. Once the
//! limb has its panel (acs3_panels.rs, step 5) both are linked from the
//! panel's `IKFKBlend` channel, and the switch sets that channel.
//!
//! PROVISIONAL (ACSF-Q11 in docs/SPECIFICATION_QUESTIONS.md): the switch
//! sets values, not keys; ACS3's keyed switch (setting keys on both modes
//! at the switch frame) comes with the animation tools.
use crate::character_rig::{CharacterRig, Side};
use crate::rig_commands::evaluated_world;
use crate::rigging::acs3_spaces::set_world_posed;
use crate::scene::Scene;
use crate::{Result, acs3_controllers::set_world, ik};
use glam::DMat4;

/// An arm or leg: module (`arm`, `leg`) and side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limb {
    pub module: &'static str,
    pub side: Side,
}

impl Limb {
    fn role(&self, piece: &str) -> String {
        format!("{}.{}.{piece}", self.module, self.side.token())
    }
    /// The FK chain: root, middle and end controller pieces.
    fn chain(&self) -> [&'static str; 3] {
        if self.module == "leg" {
            ["thigh", "shin", "foot"]
        } else {
            ["arm", "forearm", "hand"]
        }
    }
    /// `Left Leg`.
    pub fn label(&self) -> String {
        let side = if self.side == Side::Right {
            "Right"
        } else {
            "Left"
        };
        let part = if self.module == "leg" { "Leg" } else { "Arm" };
        format!("{side} {part}")
    }
}

/// The limb `role` belongs to (arm or leg pieces, FK or IK).
pub fn limb_of(role: &str) -> Option<Limb> {
    let mut parts = role.split('.');
    let module = match parts.next()? {
        "leg" => "leg",
        "arm" => "arm",
        _ => return None,
    };
    let side = match parts.next()? {
        "L" => Side::Left,
        "R" => Side::Right,
        _ => return None,
    };
    Some(Limb { module, side })
}

/// Parses `arm.L`, `leg.R`.
pub fn parse_limb(text: &str) -> Option<Limb> {
    limb_of(&format!("{}.x", text.trim()))
}

/// The limb's IK amount (1 IK, 0 FK), or None if it has no IK: its
/// panel's IK/FK Blend, or its IK piece's Blend before panels.
pub fn amount(scene: &Scene, rig: &CharacterRig, limb: Limb) -> Option<f64> {
    let root = rig.controller(&limb.role(limb.chain()[0]))?;
    let piece = scene
        .animation
        .rig
        .pieces
        .iter()
        .find(|p| p.item == root && p.kind == ik::TWO_BONE)?;
    match panel_channel(scene, rig, limb) {
        Some(v) => Some(v),
        None => Some(piece.num("blend")),
    }
}

/// The limb panel's IK/FK Blend now, if the limb has a panel.
fn panel_channel(scene: &Scene, rig: &CharacterRig, limb: Limb) -> Option<f64> {
    let panel = crate::rigging::acs3_panels::panel(rig, limb.module, limb.side)?;
    crate::rigging::acs3_links::value(scene, panel, crate::rigging::acs3_panels::IKFK)
}

/// Sets the limb's IK amount: the IK's Blend and the end (and toes)
/// controllers' Rotation constraints' Influence.
pub fn set_amount(scene: &mut Scene, rig: &CharacterRig, limb: Limb, a: f64) -> Result<()> {
    let [r, _, e] = limb.chain();
    let root = rig
        .controller(&limb.role(r))
        .ok_or("The limb has no controllers")?;
    let mut ends = vec![
        rig.controller(&limb.role(e))
            .ok_or("The limb has no end controller")?,
    ];
    if let Some(t) = rig.controller(&limb.role("footToes")) {
        ends.push(t);
    }
    // The panel's channel drives the pieces through links; set both, so
    // the pieces agree with it when read directly.
    if let Some(panel) = crate::rigging::acs3_panels::panel(rig, limb.module, limb.side)
        && let Some(u) = scene
            .animation
            .rig
            .user_channel_mut(panel, crate::rigging::acs3_panels::IKFK)
    {
        u.set(crate::rigging::acs3_panels::IKFK, a)?;
    }
    for p in scene.animation.rig.pieces.iter_mut() {
        if p.item == root && p.kind == ik::TWO_BONE {
            p.set("blend", a)?;
        } else if ends.contains(&p.item) && p.kind == "rotation" && !p.names.contains_key("acs3") {
            p.set("influence", a)?;
        }
    }
    Ok(())
}

/// Switches `limb` to IK (`ik` true) or FK, matching first when `matching`.
pub fn switch(
    scene: &mut Scene,
    rig: &CharacterRig,
    limb: Limb,
    ik: bool,
    matching: bool,
) -> Result<()> {
    if amount(scene, rig, limb).is_none() {
        return Err(format!(
            "The {} has no IK; Build Skeleton makes it",
            limb.label()
        ));
    }
    if matching {
        if ik {
            match_ik_to_fk(scene, rig, limb)?;
        } else {
            match_fk_to_ik(scene, rig, limb)?;
        }
    }
    set_amount(scene, rig, limb, if ik { 1. } else { 0. })
}

/// The FK controllers take the pose the limb has now (its IK pose).
pub fn match_fk_to_ik(scene: &mut Scene, rig: &CharacterRig, limb: Limb) -> Result<()> {
    let mut pieces: Vec<&str> = limb.chain().to_vec();
    if limb.module == "leg" {
        pieces.push("footToes");
    }
    let ids: Vec<u64> = pieces
        .iter()
        .filter_map(|p| rig.controller(&limb.role(p)))
        .collect();
    let posed: Vec<DMat4> = ids.iter().map(|&id| evaluated_world(scene, id)).collect();
    for (id, m) in ids.iter().zip(posed) {
        set_world(scene, *id, m)?;
    }
    Ok(())
}

/// The IK goal and pole go to the pose the limb has now (its FK pose):
/// the hand IK controller onto the hand, or the reverse foot moved so its
/// ankle goal sits on the foot; the pole on the side the middle bends to,
/// as far out as it was.
pub fn match_ik_to_fk(scene: &mut Scene, rig: &CharacterRig, limb: Limb) -> Result<()> {
    // The FK pose: evaluated with the limb's IK off.
    let fk = {
        let mut s = scene.clone();
        set_amount(&mut s, rig, limb, 0.)?;
        let w = |piece: &str| {
            rig.controller(&limb.role(piece))
                .map(|id| evaluated_world(&s, id))
        };
        let [r, m, e] = limb.chain();
        (w(r), w(m), w(e))
    };
    let (Some(rw), Some(mw), Some(ew)) = fk else {
        return Err(format!("The {} has no controllers", limb.label()));
    };
    let pos = |m: DMat4| m.w_axis.truncate();
    let end_ctrl = rig
        .controller(&limb.role(limb.chain()[2]))
        .expect("checked");
    if limb.module == "arm" {
        let hand = rig
            .controller(&limb.role("ikHand"))
            .ok_or("No hand IK controller")?;
        // The hand controller = goal × offset: the goal = hand × offset⁻¹.
        let off = rest_offset(scene, end_ctrl, hand);
        set_world_posed(scene, hand, ew * off.inverse())?;
    } else {
        let heel = rig
            .controller(&limb.role("ikHeel"))
            .ok_or("No reverse foot")?;
        let goal = rig
            .controller(&limb.role("ikGoal"))
            .ok_or("No ankle goal")?;
        let off = rest_offset(scene, end_ctrl, goal);
        let want_goal = ew * off.inverse();
        // The goal hangs from the heel through the foot's pivots: keep that
        // and move the heel.
        // Posed worlds: the ball controller turns the pivots between them
        // through links (acs3_ik.rs).
        let heel_to_goal = evaluated_world(scene, heel).inverse() * evaluated_world(scene, goal);
        set_world_posed(scene, heel, want_goal * heel_to_goal.inverse())?;
    }
    if let Some(pole) = rig.controller(&limb.role("pole")) {
        // Posed: a pole on another space (step 6) isn't where its
        // hierarchy says.
        let pole_world = evaluated_world(scene, pole);
        let at = pos(pole_world);
        let dist = at.distance(pos(mw)).max(1e-3);
        let (a, b, c) = (pos(rw), pos(mw), pos(ew));
        let line = (c - a).normalize_or_zero();
        let off = (b - a) - line * (b - a).dot(line);
        if off.length() > 1e-6 {
            let (_, q, _) = pole_world.to_scale_rotation_translation();
            set_world_posed(
                scene,
                pole,
                DMat4::from_rotation_translation(q, b + off.normalize() * dist),
            )?;
        }
    }
    Ok(())
}

/// The turn the end controller keeps from its goal (its Rotation
/// constraint's offset), as a matrix.
fn rest_offset(scene: &Scene, end: u64, goal: u64) -> DMat4 {
    scene
        .animation
        .rig
        .pieces
        .iter()
        .find(|p| p.item == end && p.kind == "rotation" && p.targets == [goal])
        .map_or(DMat4::IDENTITY, |p| {
            let r = p.vec3("offset.rot.");
            DMat4::from_quat(glam::DQuat::from_euler(glam::EulerRot::XYZ, r.x, r.y, r.z))
        })
}

/// In the Animate context, whether controller `item` belongs to the mode
/// its limb isn't in (FK controllers of an IK limb, IK controllers of an
/// FK limb), so it hides.
pub fn off_mode(scene: &Scene, rig: &CharacterRig, item: u64) -> bool {
    let Some(role) = rig
        .controllers
        .iter()
        .find(|p| p.item == item)
        .map(|p| p.role.as_str())
    else {
        return false;
    };
    let Some(limb) = limb_of(role) else {
        return false;
    };
    let Some(a) = amount(scene, rig, limb) else {
        return false;
    };
    let piece = role.rsplit('.').next().unwrap_or("");
    let fk_piece = limb.chain().contains(&piece) || piece == "footToes";
    if crate::acs3_ik::is_ik_role(role) {
        a <= 0.
    } else {
        fk_piece && a >= 1.
    }
}
