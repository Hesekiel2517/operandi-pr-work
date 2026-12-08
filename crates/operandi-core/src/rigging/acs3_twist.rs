//! Twist spreading on the Auto Rig's limbs (ACS3 port phase 2 step 5): the
//! thigh, shin, upper arm and forearm joints and their twist joints share
//! a limb's twist between them by the Leg and Arm panels' Minimum,
//! Maximum and Auto Twist channels, and the Twist Constraint that does it.
//!
//! Adapted from Auto Character System 3 by Lukasz Pazera
//! (github.com/lukpazera/AutoCharacterSystem at 6805cdf6), Copyright (c)
//! 2024 Lukasz Pazera, MIT licence: LICENSES/MIT-AutoCharacterSystem.txt
//! (also in NOTICE). From the Biped preset (`Presets/Rigs/Biped.lxp`) and
//! `modules/base_twist.py`, `modules/biped_leg.py`, `modules/arm.py`:
//!
//! - Each section's panel channels: `<Section>AutoTwist` (on/off amount),
//!   `<Section>MinimumTwist` and `<Section>MaximumTwist` (Thigh 0..1, Shin
//!   0..0.5, Arm 0..1, Forearm 0..1 by default).
//! - The section joint itself takes the minimum (`ThighOutputWRot_mtxBlend`
//!   blends by `ThighMinimumTwist`); its twist joints spread from the
//!   minimum to the maximum along the bone.
//! - Upper sections (thigh, upper arm) take the twist of their own
//!   controller from the controller above (the joint untwists towards the
//!   hip or shoulder); lower sections (shin, forearm) take the twist of
//!   the foot or hand.
//!
//! How it is built here: a Twist Constraint (`twist`) on each joint reads
//! the twist of its source controller about the bone, measured from its
//! reference item, and turns the joint about its own bone by Amount times
//! that twist. Amount is an Expression of the panel's three channels.
//!
//! PROVISIONAL (ACSF-Q14 in docs/SPECIFICATION_QUESTIONS.md): twist joint
//! `i` of `n` takes min + (max − min)·i/n (the last one the maximum); the
//! twist is the swing-twist split about the rest bone. Manual Twist
//! (`<Section>ManualTwist`, an angle) is added to the section's twist and
//! spread the same way (minimum on the section joint, minimum to maximum
//! along its twist joints) whether Auto Twist is on or not (leftovers
//! batch 1, ACSF-Q49).
use crate::Result;
use crate::character_rig::{CharacterRig, Side};
use crate::rig::Piece;
use crate::rigging::acs3_links::{self as links, number};
use crate::scene::Scene;
use glam::{DMat4, DQuat, DVec3, EulerRot};

/// The kind name of the Twist Constraint.
pub const KIND: &str = "twist";

/// The Twist Constraint's channels after `enable`.
pub const CHANNELS: [&str; 11] = [
    "amount",
    "add",
    "axis.X",
    "axis.Y",
    "axis.Z",
    "own.X",
    "own.Y",
    "own.Z",
    "offset.rot.X",
    "offset.rot.Y",
    "offset.rot.Z",
];

/// A Twist Constraint channel's default.
pub fn default_value(name: &str) -> Option<f64> {
    Some(match name {
        "amount" | "add" => 0.,
        "axis.X" | "axis.Y" | "own.X" | "own.Y" => 0.,
        "axis.Z" | "own.Z" => 1.,
        n if n.starts_with("offset.rot.") => 0.,
        _ => return None,
    })
}

/// The signed angle of `q`'s twist about unit `axis` (swing-twist split).
pub fn twist_angle(q: DQuat, axis: DVec3) -> f64 {
    let q = if q.w < 0. { -q } else { q };
    let along = DVec3::new(q.x, q.y, q.z).dot(axis);
    2. * along.atan2(q.w)
}

fn rot(m: DMat4) -> DQuat {
    let (_, q, _) = m.to_scale_rotation_translation();
    q.normalize()
}

/// The Twist Constraint on world `w`: the source's (`targets[0]`) turn in
/// the reference's (`refs["reference"]`) frame, against its rest turn
/// (`offset.rot`), split about `axis` (in the reference's frame); the item
/// turns about its own `own` axis by `amount` times that twist.
pub fn constrain(p: &Piece, w: DMat4, look: &dyn Fn(u64) -> DMat4) -> DMat4 {
    let (Some(&source), Some(&reference)) = (p.targets.first(), p.refs.get("reference")) else {
        return w;
    };
    let (amount, add) = (p.num("amount"), p.num("add"));
    let (axis, own) = (
        p.vec3("axis.").normalize_or_zero(),
        p.vec3("own.").normalize_or_zero(),
    );
    if (amount == 0. && add == 0.) || axis == DVec3::ZERO || own == DVec3::ZERO {
        return w;
    }
    let r = p.vec3("offset.rot.");
    let rest = DQuat::from_euler(EulerRot::XYZ, r.x, r.y, r.z);
    let rel = rot(look(reference)).inverse() * rot(look(source));
    let theta = twist_angle((rel * rest.inverse()).normalize(), axis);
    let (s, q, t) = w.to_scale_rotation_translation();
    DMat4::from_scale_rotation_translation(
        s,
        (q * DQuat::from_axis_angle(own, amount * theta + add)).normalize(),
        t,
    )
}

/// One limb section with twist: module, side, piece (its joint and
/// controller role), the next joint along, and its panel channel prefix.
struct Section {
    module: &'static str,
    piece: &'static str,
    next: &'static str,
    prefix: &'static str,
    upper: bool,
}

const SECTIONS: [Section; 4] = [
    Section {
        module: "leg",
        piece: "thigh",
        next: "shin",
        prefix: "Thigh",
        upper: true,
    },
    Section {
        module: "leg",
        piece: "shin",
        next: "foot",
        prefix: "Shin",
        upper: false,
    },
    Section {
        module: "arm",
        piece: "arm",
        next: "forearm",
        prefix: "Arm",
        upper: true,
    },
    Section {
        module: "arm",
        piece: "forearm",
        next: "hand",
        prefix: "Forearm",
        upper: false,
    },
];

/// The Thigh/Shin/Arm/Forearm twist channels of a Leg or Arm panel.
pub fn channels(module: &str) -> Vec<links::Channel> {
    let mut out = Vec::new();
    for s in SECTIONS.iter().filter(|s| s.module == module) {
        // ACS3's defaults: the shin spreads to half the foot's twist.
        let max = if s.piece == "shin" { 0.5 } else { 1. };
        let (auto, min_n, max_n, auto_d, min_d, max_d) = match s.prefix {
            "Thigh" => (
                "ThighAutoTwist",
                "ThighMinimumTwist",
                "ThighMaximumTwist",
                "Thigh Auto Twist",
                "Thigh Minimum Twist",
                "Thigh Maximum Twist",
            ),
            "Shin" => (
                "ShinAutoTwist",
                "ShinMinimumTwist",
                "ShinMaximumTwist",
                "Shin Auto Twist",
                "Shin Minimum Twist",
                "Shin Maximum Twist",
            ),
            "Arm" => (
                "ArmAutoTwist",
                "ArmMinimumTwist",
                "ArmMaximumTwist",
                "Upper Arm Auto Twist",
                "Upper Arm Minimum Twist",
                "Upper Arm Maximum Twist",
            ),
            _ => (
                "ForearmAutoTwist",
                "ForearmMinimumTwist",
                "ForearmMaximumTwist",
                "Forearm Auto Twist",
                "Forearm Minimum Twist",
                "Forearm Maximum Twist",
            ),
        };
        out.push(links::percent(auto, auto_d, 1.));
        out.push(links::percent(min_n, min_d, 0.));
        out.push(links::percent(max_n, max_d, max));
    }
    out.extend(
        SECTIONS
            .iter()
            .filter(|s| s.module == module)
            .map(|s| match s.prefix {
                "Thigh" => links::angle("ThighManualTwist", "Thigh Manual Twist"),
                "Shin" => links::angle("ShinManualTwist", "Shin Manual Twist"),
                "Arm" => links::angle("ArmManualTwist", "Upper Arm Manual Twist"),
                _ => links::angle("ForearmManualTwist", "Forearm Manual Twist"),
            }),
    );
    out
}

/// Makes the Twist Constraints on `side`'s `module` (leg or arm) joints,
/// their Amount driven by `panel`'s twist channels. Wiring carries `tag`.
pub fn build(
    scene: &mut Scene,
    rig: &CharacterRig,
    module: &str,
    side: Side,
    panel: u64,
    tag: &str,
) -> Result<()> {
    let role = |piece: &str| format!("{module}.{}.{piece}", side.token());
    for s in SECTIONS.iter().filter(|s| s.module == module) {
        let (Some(joint), Some(next_j), Some(ctrl), Some(next_c)) = (
            rig.joint(&role(s.piece)),
            rig.joint(&role(s.next)),
            rig.controller(&role(s.piece)),
            rig.controller(&role(s.next)),
        ) else {
            continue;
        };
        let (source, reference) = if s.upper {
            let Some(up) = scene.item(ctrl).and_then(|i| i.parent) else {
                continue;
            };
            (ctrl, up)
        } else {
            (next_c, ctrl)
        };
        let world = |id: u64| scene.world_matrix(id).unwrap_or(DMat4::IDENTITY);
        let bone = world(next_j).w_axis.truncate() - world(joint).w_axis.truncate();
        if bone.length_squared() < 1e-18 {
            continue;
        }
        let rq = rot(world(reference));
        let axis = rq.inverse() * bone.normalize();
        let rest = rq.inverse() * rot(world(source));
        let (rx, ry, rz) = rest.to_euler(EulerRot::XYZ);
        let n = (1..)
            .take_while(|i| rig.joint(&role(&format!("{}Twist{i}", s.piece))).is_some())
            .count();
        let (auto, mn, mx) = (
            format!("{}AutoTwist", s.prefix),
            format!("{}MinimumTwist", s.prefix),
            format!("{}MaximumTwist", s.prefix),
        );
        let manual = format!("{}ManualTwist", s.prefix);
        // (item, Amount expression, Add expression)
        let mut items: Vec<(u64, String, String)> = vec![(
            joint,
            if s.upper {
                "a * (mn - 1)".into()
            } else {
                "a * mn".into()
            },
            "m * mn".into(),
        )];
        for i in 1..=n {
            if let Some(j) = rig.joint(&role(&format!("{}Twist{i}", s.piece))) {
                // Relative to the section joint they hang from, which has
                // the minimum already.
                let k = number(i as f64 / n as f64);
                items.push((
                    j,
                    format!("a * (mx - mn) * {k}"),
                    format!("m * (mx - mn) * {k}"),
                ));
            }
        }
        let items: Vec<(u64, String, String, DVec3)> = items
            .into_iter()
            .map(|(item, expr, add)| {
                let own = rot(world(item)).inverse() * bone.normalize();
                (item, expr, add, own)
            })
            .collect();
        for (item, expr, add, own) in items {
            let id = links::new_id(scene)?;
            let mut p = Piece::new(id, KIND, item, vec![source]);
            p.refs.insert("reference".into(), reference);
            for (name, v) in [
                ("axis.X", axis.x),
                ("axis.Y", axis.y),
                ("axis.Z", axis.z),
                ("own.X", own.x),
                ("own.Y", own.y),
                ("own.Z", own.z),
                ("offset.rot.X", rx),
                ("offset.rot.Y", ry),
                ("offset.rot.Z", rz),
            ] {
                p.set(name, crate::rig::clean(v))?;
            }
            p.names.insert("acs3".into(), tag.into());
            scene.animation.rig.pieces.push(p);
            links::expression(
                scene,
                tag,
                &[
                    ("a", panel, auto.as_str()),
                    ("mn", panel, mn.as_str()),
                    ("mx", panel, mx.as_str()),
                ],
                &expr,
                (id, "amount"),
            )?;
            links::expression(
                scene,
                tag,
                &[
                    ("m", panel, manual.as_str()),
                    ("mn", panel, mn.as_str()),
                    ("mx", panel, mx.as_str()),
                ],
                &add,
                (id, "add"),
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twist_angle_reads_the_turn_about_the_axis_only() {
        let a = DVec3::Z;
        let q = DQuat::from_rotation_z(0.7);
        assert!((twist_angle(q, a) - 0.7).abs() < 1e-12);
        assert!(twist_angle(DQuat::from_rotation_x(0.9), a).abs() < 1e-12);
        let both = DQuat::from_rotation_x(0.4) * DQuat::from_rotation_z(-0.3);
        assert!((twist_angle(both, a) + 0.3).abs() < 0.05);
    }

    #[test]
    fn the_constraint_turns_its_item_by_amount_times_the_twist() {
        let mut p = Piece::new(9, KIND, 1, vec![2]);
        p.refs.insert("reference".into(), 3);
        p.set("amount", 0.5).unwrap();
        let source = DMat4::from_rotation_z(0.8);
        let look = |id: u64| {
            if id == 2 { source } else { DMat4::IDENTITY }
        };
        let w = constrain(&p, DMat4::from_translation(DVec3::X), &look);
        let (_, q, t) = w.to_scale_rotation_translation();
        assert!((t - DVec3::X).length() < 1e-12);
        assert!((q.angle_between(DQuat::from_rotation_z(0.4))).abs() < 1e-9);
    }
}
