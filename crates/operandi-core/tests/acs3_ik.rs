//! ACS3 port phase 2 step 3 (`acs3_ik.rs`): IK legs with ACS3's reverse
//! foot and knee pole, IK arms (off until the IK/FK switch), all made by
//! Build Skeleton on top of the FK controllers.
use glam::{DMat4, DQuat, DVec3};
use operandi_core::character_rig::CharacterRig;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn rig(e: &Editor) -> CharacterRig {
    e.scene.character_rigs().last().expect("a rig").clone()
}

fn posed(e: &Editor, id: u64) -> DMat4 {
    rig_commands::evaluated_world(&e.scene, id)
}

fn at(e: &Editor, id: u64) -> DVec3 {
    posed(e, id).w_axis.truncate()
}

fn near(a: DVec3, b: DVec3, tol: f64) {
    assert!(a.distance(b) < tol, "{a} vs {b}");
}

fn built() -> Editor {
    let mut e = Editor::default();
    ok(&mut e, "operandi.acs.rigAdd height:2");
    ok(&mut e, "operandi.acs.build");
    ok(&mut e, "operandi.acs.context context:animate");
    e
}

/// Moves item `id` by `by` in world space (its parent's axes are square
/// to the world at rest).
fn nudge(e: &mut Editor, id: u64, by: DVec3) {
    let parent = e.scene.item(id).unwrap().parent;
    let pw = parent.map_or(DMat4::IDENTITY, |p| e.scene.world_matrix(p).unwrap());
    let local = pw.inverse().transform_vector3(by);
    e.scene.item_mut(id).unwrap().transform.translation += local;
}

/// Turns item `id` by `q` about its own centre, in world terms.
fn turn(e: &mut Editor, id: u64, q: DQuat) {
    let w = e.scene.world_matrix(id).unwrap();
    let parent = e.scene.item(id).unwrap().parent;
    let pw = parent.map_or(DMat4::IDENTITY, |p| e.scene.world_matrix(p).unwrap());
    let (_, wq, t) = w.to_scale_rotation_translation();
    let local = pw.inverse() * DMat4::from_rotation_translation(q * wq, t);
    let (_, lq, _) = local.to_scale_rotation_translation();
    let item = e.scene.item_mut(id).unwrap();
    item.transform.rotation = item.transform.angles_for(lq);
}

#[test]
fn build_makes_acs3s_ik_controllers_and_rest_is_unchanged() {
    let e = built();
    let r = rig(&e);
    let c = |role: &str| r.controller(role).unwrap_or_else(|| panic!("{role}"));
    let name = |id: u64| e.scene.item(id).unwrap().name.clone();
    let parent = |id: u64| e.scene.item(id).unwrap().parent;
    assert_eq!(name(c("leg.L.ikHeel")), "Left.Leg_RevHeel (Ctrl)");
    assert_eq!(name(c("leg.R.ikBall")), "Right.Leg_RevFootBall (Ctrl)");
    assert_eq!(name(c("arm.L.ikHand")), "Left.Arm_Hand_IK (Ctrl)");
    assert_eq!(name(c("leg.L.pole")), "Left.Leg_UpVector (Ctrl)");
    // The reverse foot: heel, tip, the bank and ball pivots, the twist
    // ring, the ankle goal; the ball (a driver) and toes from the tip.
    assert_eq!(parent(c("leg.L.ikTip")), Some(c("leg.L.ikHeel")));
    assert_eq!(parent(c("leg.L.ikBall")), Some(c("leg.L.ikTip")));
    assert_eq!(parent(c("leg.L.ikToes")), Some(c("leg.L.ikTip")));
    assert_eq!(parent(c("leg.L.bankInner")), Some(c("leg.L.ikTip")));
    assert_eq!(parent(c("leg.L.bankOuter")), Some(c("leg.L.bankInner")));
    assert_eq!(parent(c("leg.L.ballDriven")), Some(c("leg.L.bankOuter")));
    assert_eq!(parent(c("leg.L.footTwist")), Some(c("leg.L.ballDriven")));
    assert_eq!(parent(c("leg.L.ikGoal")), Some(c("leg.L.footTwist")));
    assert!(!e.scene.item(c("leg.L.ikGoal")).unwrap().visible);
    assert_eq!(parent(c("leg.L.ikHeel")), Some(c("root.C.main")));
    // Placed on the guides and joints.
    near(
        at(&e, c("leg.L.ikHeel")),
        at(&e, r.guide("leg.L.heel").unwrap()),
        1e-9,
    );
    near(
        at(&e, c("leg.L.ikGoal")),
        at(&e, r.joint("leg.L.foot").unwrap()),
        1e-9,
    );
    // The knee pole in front of the knee, the elbow pole behind.
    assert!(at(&e, c("leg.L.pole")).z > at(&e, r.joint("leg.L.shin").unwrap()).z + 0.3);
    assert!(at(&e, c("arm.L.pole")).z < at(&e, r.joint("arm.L.forearm").unwrap()).z - 0.3);
    // Legs IK, arms FK.
    let blend = |ctrl: &str| {
        e.scene
            .animation
            .rig
            .pieces
            .iter()
            .find(|p| p.item == c(ctrl) && p.kind == ik::TWO_BONE)
            .unwrap()
            .num("blend")
    };
    assert_eq!((blend("leg.R.thigh"), blend("arm.R.arm")), (1., 0.));
    // At rest no joint moves.
    for p in &r.joints {
        let (a, b) = (posed(&e, p.item), e.scene.world_matrix(p.item).unwrap());
        assert!(a.abs_diff_eq(b, 1e-6), "{} moved at rest", p.role);
    }
}

#[test]
fn moving_the_heel_plants_the_foot_and_bends_the_knee_forward() {
    let mut e = built();
    let r = rig(&e);
    let (foot, knee) = (
        r.joint("leg.L.foot").unwrap(),
        r.joint("leg.L.shin").unwrap(),
    );
    let (foot0, knee0) = (at(&e, foot), at(&e, knee));
    let heel = r.controller("leg.L.ikHeel").unwrap();
    nudge(&mut e, heel, DVec3::new(0., 0.3, 0.1));
    near(at(&e, foot), foot0 + DVec3::new(0., 0.3, 0.1), 1e-6);
    // The knee bends out towards its pole, the thigh stays at the hip.
    assert!(at(&e, knee).z > knee0.z + 0.05);
    near(
        at(&e, r.joint("leg.L.thigh").unwrap()),
        e.scene
            .world_matrix(r.joint("leg.L.thigh").unwrap())
            .unwrap()
            .w_axis
            .truncate(),
        1e-9,
    );
    // Bone lengths hold.
    let thigh = at(&e, r.joint("leg.L.thigh").unwrap());
    let (l1, l2) = (thigh.distance(knee0), knee0.distance(foot0));
    assert!((thigh.distance(at(&e, knee)) - l1).abs() < 1e-6);
    assert!((at(&e, knee).distance(at(&e, foot)) - l2).abs() < 1e-6);
}

#[test]
fn rolling_on_the_ball_lifts_the_heel_and_the_toes_stay_down() {
    let mut e = built();
    let r = rig(&e);
    let (foot, toes) = (
        r.joint("leg.L.foot").unwrap(),
        r.joint("leg.L.footToes").unwrap(),
    );
    let (foot0, toes0) = (at(&e, foot), at(&e, toes));
    let ball = r.controller("leg.L.ikBall").unwrap();
    // Roll forward over the ball: the ankle rises and comes forward.
    turn(&mut e, ball, DQuat::from_rotation_x(0.5));
    assert!(
        at(&e, foot).y > foot0.y + 0.02,
        "{} vs {}",
        at(&e, foot),
        foot0
    );
    near(at(&e, toes), toes0, 1e-6);
    // The toes keep their turn (flat on the floor).
    let (_, q0, _) = e
        .scene
        .world_matrix(toes)
        .unwrap()
        .to_scale_rotation_translation();
    let (_, q1, _) = posed(&e, toes).to_scale_rotation_translation();
    assert!(q0.angle_between(q1) < 1e-6);
    // The toe controller lifts the toes on their own.
    let lift = r.controller("leg.L.ikToes").unwrap();
    turn(&mut e, lift, DQuat::from_rotation_x(-0.4));
    let (_, q2, _) = posed(&e, toes).to_scale_rotation_translation();
    assert!((q1.angle_between(q2) - 0.4).abs() < 1e-6);
}

#[test]
fn arm_ik_follows_the_hand_controller_once_on() {
    let mut e = built();
    let r = rig(&e);
    let hand = r.joint("arm.L.hand").unwrap();
    let hand0 = at(&e, hand);
    let ik_hand = r.controller("arm.L.ikHand").unwrap();
    nudge(&mut e, ik_hand, DVec3::new(-0.15, 0.1, 0.1));
    near(at(&e, hand), hand0, 1e-9);
    // The arm panel's IK/FK Blend turns the IK on (acs3_panels.rs).
    let panel = r.controller("arm.L.panel").unwrap();
    ok(
        &mut e,
        &format!("operandi.rig.userChannelSet item:{panel} name:IKFKBlend value:1"),
    );
    near(at(&e, hand), hand0 + DVec3::new(-0.15, 0.1, 0.1), 1e-6);
}

#[test]
fn rebuild_keeps_ik_items_and_amounts_and_saves() {
    let mut e = built();
    let r = rig(&e);
    let heel = r.controller("leg.L.ikHeel").unwrap();
    let arm_c = r.controller("arm.L.arm").unwrap();
    for p in e.scene.animation.rig.pieces.iter_mut() {
        if p.item == arm_c && p.kind == ik::TWO_BONE {
            p.set("blend", 0.5).unwrap();
        }
    }
    let n = e.scene.animation.rig.pieces.len();
    ok(&mut e, "operandi.acs.context context:guide");
    ok(
        &mut e,
        "operandi.acs.guideMove guide:leg.L.heel position:0.17,0,-0.12",
    );
    ok(&mut e, "operandi.acs.build");
    let r2 = rig(&e);
    assert_eq!(r2.controller("leg.L.ikHeel"), Some(heel));
    near(
        e.scene.world_matrix(heel).unwrap().w_axis.truncate(),
        DVec3::new(0.17, 0., -0.12),
        1e-9,
    );
    assert_eq!(e.scene.animation.rig.pieces.len(), n);
    let blend = e
        .scene
        .animation
        .rig
        .pieces
        .iter()
        .find(|p| p.item == arm_c && p.kind == ik::TWO_BONE)
        .unwrap()
        .num("blend");
    assert_eq!(blend, 0.5);
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back.character_rigs(), e.scene.character_rigs());
    assert_eq!(back.animation.rig.pieces, e.scene.animation.rig.pieces);
}
