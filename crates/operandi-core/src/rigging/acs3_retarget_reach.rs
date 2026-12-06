//! The full-body part of the retarget bake (ACS3 port, leftovers batch
//! 4): after every controller has taken its source joint's turn
//! (acs3_retarget.rs), each arm and leg bends so its hand or foot reaches
//! where the source's is. Turns alone put a longer- or shorter-limbed
//! character's feet off the floor and let them slide; ACS3 avoids that by
//! handing the bake to Modo's Full Body IK retargeting, which this port
//! can't use. This is our own small solve in its place (Auto Character
//! System 3 by Lukasz Pazera, MIT, for what it stands in for).
//!
//! - Feet: the ankle moves from its rest place as the source's ankle
//!   moves from its own, scaled by the hip heights (the same scale the
//!   hips get), so a planted source foot stays planted and on the floor.
//! - Hands: the wrist sits, from the shoulder, in the source's direction
//!   and at the same share of the arm's full reach.
//! - Each limb is a two-bone solve on its FK controllers in the plane it
//!   already bends in (so the knee or elbow keeps pointing the source's
//!   way, or the source's when it is straight); a target out of reach
//!   straightens the limb towards it.
//!   The hand and foot keep the world turn the source gave them.
//!
//! PROVISIONAL (ACSF-Q60 in docs/SPECIFICATION_QUESTIONS.md).
use crate::Result;
use crate::rigging::acs3_retarget::{Rest, Target, angles_near, rotation, world};
use crate::scene::Scene;
use glam::{DMat4, DQuat, DVec3};

/// The limbs the solve bends: upper, lower and end controller roles.
const LIMBS: [[&str; 3]; 4] = [
    ["leg.L.thigh", "leg.L.shin", "leg.L.foot"],
    ["leg.R.thigh", "leg.R.shin", "leg.R.foot"],
    ["arm.L.arm", "arm.L.forearm", "arm.L.hand"],
    ["arm.R.arm", "arm.R.forearm", "arm.R.hand"],
];

/// How far short of straight a limb stops (a share of its length), so the
/// bend plane never collapses.
const STRAIGHT: f64 = 1. - 1e-4;

/// Bones shorter than this (metres) can't be bent.
const MIN_BONE: f64 = 1e-6;

/// An end this near its goal (metres) is left as the turn solve put it,
/// so a character built like its source keeps exactly the source's turns.
const THERE: f64 = 1e-7;

/// One limb's controllers and sources.
struct Limb {
    ctrl: [u64; 3],
    source: [u64; 3],
    foot: bool,
}

/// The limbs whose three controllers are all linked.
fn limbs(targets: &[Target]) -> Vec<Limb> {
    let find = |role: &str| targets.iter().find(|t| t.link.role == role);
    LIMBS
        .iter()
        .filter_map(|roles| {
            let t = [find(roles[0])?, find(roles[1])?, find(roles[2])?];
            Some(Limb {
                ctrl: t.map(|t| t.ctrl),
                source: t.map(|t| t.link.source),
                foot: roles[0].starts_with("leg"),
            })
        })
        .collect()
}

/// Bends each linked arm and leg of `work` (already posed by the turn
/// solve) so its end reaches the source's.
pub(crate) fn reach(
    work: &mut Scene,
    targets: &[Target],
    rest: &Rest,
    cache: &mut crate::rig_eval::RigCache,
) -> Result<()> {
    let limbs = limbs(targets);
    if limbs.is_empty() {
        return Ok(());
    }
    let posed = crate::rig_eval::evaluate_cached(work, cache);
    for limb in &limbs {
        let w = limb.ctrl.map(|c| world(work, &posed, c));
        let s = limb.source.map(|c| world(work, &posed, c));
        let goal = goal(limb, &w, &s, rest);
        let hint = s[1].w_axis.truncate() - s[0].w_axis.truncate();
        let Some([upper, lower]) = bend(&w, goal, hint) else {
            continue;
        };
        let parent = parent_world(work, &posed, limb.ctrl[0]);
        let end = rotation(&w[2]);
        // World turns for the two bones, the end keeping its own.
        let new_upper = upper * rotation(&w[0]);
        let new_lower = lower * upper * rotation(&w[1]);
        set_local(work, limb.ctrl[0], rotation(&parent).inverse() * new_upper)?;
        set_local(work, limb.ctrl[1], new_upper.inverse() * new_lower)?;
        set_local(work, limb.ctrl[2], new_lower.inverse() * end)?;
    }
    Ok(())
}

/// Where the limb's end should be: a foot from its rest place, a hand from
/// its shoulder (see the module notes).
fn goal(limb: &Limb, w: &[DMat4; 3], s: &[DMat4; 3], rest: &Rest) -> DVec3 {
    let at = |m: &DMat4| m.w_axis.truncate();
    if limb.foot {
        let src_rest = at(&rest.source[&limb.source[2]]);
        let ctrl_rest = at(&rest.controller[&limb.ctrl[2]]);
        return ctrl_rest + (at(&s[2]) - src_rest) * rest.scale;
    }
    let length = |p: [DVec3; 3]| (p[1] - p[0]).length() + (p[2] - p[1]).length();
    let rig_len = length(limb.ctrl.map(|c| at(&rest.controller[&c])));
    let src_len = length(limb.source.map(|c| at(&rest.source[&c])));
    if src_len < MIN_BONE {
        return at(&w[2]);
    }
    at(&w[0]) + (at(&s[2]) - at(&s[0])) * (rig_len / src_len)
}

/// The world turns of the upper and lower bone that put the end of the
/// chain `w` (upper, lower, end worlds) on `goal`, bending in the plane it
/// bends in now, else the one `hint` (the source's knee or elbow, from
/// the limb's root) points into; none when a bone has no length or the
/// end is there already.
fn bend(w: &[DMat4; 3], goal: DVec3, hint: DVec3) -> Option<[DQuat; 2]> {
    let [a, b, c] = w.map(|m| m.w_axis.truncate());
    let (l1, l2) = ((b - a).length(), (c - b).length());
    if l1 < MIN_BONE || l2 < MIN_BONE || (goal - c).length() < THERE {
        return None;
    }
    let dir = (goal - a)
        .try_normalize()
        .or_else(|| (c - a).try_normalize())?;
    let d = (goal - a)
        .length()
        .clamp((l1 - l2).abs() + MIN_BONE, l1 + l2);
    let side = |v: DVec3| (v - dir * v.dot(dir)).try_normalize();
    let bend_dir = side(b - a).or_else(|| side(hint));
    let (knee, end) = match bend_dir {
        Some(out_dir) if d < (l1 + l2) * STRAIGHT => {
            // The knee or elbow: along dir by `along`, out by `out`.
            let along = (l1 * l1 - l2 * l2 + d * d) / (2. * d);
            let out = (l1 * l1 - along * along).max(0.).sqrt();
            (a + dir * along + out_dir * out, a + dir * d)
        }
        // Out of reach, or no way to tell which way it bends: straight.
        _ => (a + dir * l1, a + dir * (l1 + l2)),
    };
    let upper = DQuat::from_rotation_arc((b - a) / l1, (knee - a) / l1);
    let lower_now = (upper * (c - b)) / l2;
    let lower = DQuat::from_rotation_arc(lower_now, (end - knee).try_normalize()?);
    Some([upper, lower])
}

/// The world of `id`'s parent.
fn parent_world(scene: &Scene, posed: &crate::rig_eval::RigResult, id: u64) -> DMat4 {
    scene
        .item(id)
        .and_then(|i| i.parent)
        .map_or(DMat4::IDENTITY, |p| world(scene, posed, p))
}

/// Sets `id`'s rotation channels to `local`, the angles nearest its own.
fn set_local(scene: &mut Scene, id: u64, local: DQuat) -> Result<()> {
    let item = scene.item_mut(id).ok_or("A controller went missing")?;
    let near = item.transform.rotation;
    let order = item.transform.rotation_order();
    item.transform.rotation = angles_near(order, local.normalize(), near);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(p: DVec3) -> DMat4 {
        DMat4::from_translation(p)
    }

    #[test]
    fn a_bent_leg_reaches_a_nearer_goal_in_its_own_plane() {
        // Hip at the top, knee bent forward (+Z), ankle under the hip.
        let w = [
            at(DVec3::new(0., 1., 0.)),
            at(DVec3::new(0., 0.55, 0.2)),
            at(DVec3::new(0., 0.1, 0.)),
        ];
        let goal = DVec3::new(0., 0.4, 0.1);
        let [upper, lower] = bend(&w, goal, DVec3::Z).unwrap();
        let [a, b, c] = w.map(|m| m.w_axis.truncate());
        let knee = a + upper * (b - a);
        let ankle = knee + lower * upper * (c - b);
        assert!((ankle - goal).length() < 1e-9, "{ankle}");
        assert!(knee.z > 0.2, "the knee still points forward: {knee}");
        assert!(knee.x.abs() < 1e-9 && ankle.x.abs() < 1e-9);
    }

    #[test]
    fn a_straight_leg_bends_the_way_the_source_does() {
        let w = [
            at(DVec3::new(0., 1., 0.)),
            at(DVec3::new(0., 0.5, 0.)),
            at(DVec3::ZERO),
        ];
        let [upper, _] = bend(&w, DVec3::new(0., 0.3, 0.), DVec3::new(0., -0.4, 0.3)).unwrap();
        let knee = w[0].w_axis.truncate() + upper * DVec3::new(0., -0.5, 0.);
        assert!(knee.z > 0.1, "{knee}");
    }

    #[test]
    fn an_end_on_its_goal_is_left_alone() {
        let w = [at(DVec3::Y), at(DVec3::new(0., 0.5, 0.1)), at(DVec3::ZERO)];
        assert!(bend(&w, DVec3::ZERO, DVec3::Z).is_none());
    }

    #[test]
    fn a_goal_out_of_reach_straightens_the_limb_towards_it() {
        let w = [
            at(DVec3::ZERO),
            at(DVec3::new(0., -0.5, 0.1)),
            at(DVec3::new(0., -1., 0.)),
        ];
        let [upper, lower] = bend(&w, DVec3::new(0., -5., 0.), DVec3::Z).unwrap();
        let [a, b, c] = w.map(|m| m.w_axis.truncate());
        let knee = a + upper * (b - a);
        let ankle = knee + lower * upper * (c - b);
        let full = (b - a).length() + (c - b).length();
        assert!((ankle.length() - full).abs() < 1e-3 * full);
        assert!(ankle.y < -0.99 * full);
    }
}
