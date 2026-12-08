//! ACS3 port phase 2 step 5 (`acs3_stretch.rs`, `acs3_panels.rs`,
//! `acs3_twist.rs`, the rest of `acs3_ik.rs`'s reverse foot): stretch
//! controllers, panel controllers and what their channels drive.
use glam::{DMat4, DQuat, DVec3};
use operandi_core::character_rig::{self, CharacterRig};
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn err(e: &mut Editor, text: &str) -> String {
    command_line::run_line(e, text)
        .expect("headless")
        .expect_err("should be refused")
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

fn joint(e: &Editor, role: &str) -> DVec3 {
    at(e, rig(e).joint(role).unwrap_or_else(|| panic!("{role}")))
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

/// Turns item `id` by `q` about its own centre, in world terms.
fn turn(e: &mut Editor, id: u64, q: DQuat) {
    let w = posed(e, id);
    let parent = e.scene.item(id).unwrap().parent;
    let pw = parent.map_or(DMat4::IDENTITY, |p| posed(e, p));
    let (_, wq, t) = w.to_scale_rotation_translation();
    let local = pw.inverse() * DMat4::from_rotation_translation(q * wq, t);
    let (_, lq, _) = local.to_scale_rotation_translation();
    let item = e.scene.item_mut(id).unwrap();
    item.transform.rotation = item.transform.angles_for(lq);
}

fn rot(m: DMat4) -> DQuat {
    m.to_scale_rotation_translation().1
}

#[test]
fn build_makes_acs3s_stretch_and_panel_controllers_and_rest_is_unchanged() {
    let e = built();
    let r = rig(&e);
    let c = |role: &str| r.controller(role).unwrap_or_else(|| panic!("{role}"));
    let name = |id: u64| e.scene.item(id).unwrap().name.clone();
    for (role, n) in [
        ("leg.L.stretch", "Left.Leg_Stretch (Ctrl)"),
        ("arm.R.stretch", "Right.Arm_Stretch (Ctrl)"),
        ("neck.C.stretch", "Neck_Stretch (Ctrl)"),
        ("head.C.stretch", "Head_Stretch (Ctrl)"),
        ("root.C.stretch", "Root_Stretch (Ctrl)"),
        ("spine.C.hipsStretch", "Spine_HipsStretch (Ctrl)"),
        ("spine.C.chestStretch", "Spine_ChestStretch (Ctrl)"),
        ("leg.L.panel", "Left.Leg_Panel (Ctrl)"),
        ("arm.R.panel", "Right.Arm_Panel (Ctrl)"),
        ("spine.C.panel", "Spine_Panel (Ctrl)"),
        ("neck.C.panel", "Neck_Panel (Ctrl)"),
        ("thumb.L.panel", "Left.Thumb_Panel (Ctrl)"),
        ("pinky.R.panel", "Right.Pinky_Panel (Ctrl)"),
        ("leg.L.footTwist", "Left.Leg_RevFootTwist (Ctrl)"),
        ("leg.R.kneeOrient", "Right.Leg_KneeOrientation (Ctrl)"),
    ] {
        assert_eq!(name(c(role)), n);
    }
    // Stretch controllers are ACS3's cylinders, panels its circles and
    // boxes.
    let look = |role: &str| acs3_controllers::look(&r, role).unwrap().shape;
    assert_eq!(look("leg.L.stretch"), acs3_controllers::Shape::Cylinder);
    assert_eq!(look("leg.L.panel"), acs3_controllers::Shape::Circle);
    assert_eq!(look("arm.L.panel"), acs3_controllers::Shape::Box);
    assert!(acs3_controllers::shape_lines(&e.scene, c("leg.L.stretch")).len() > 40);
    // ACS3's channels and defaults on the panels.
    let v = |role: &str, ch: &str| {
        e.scene
            .animation
            .rig
            .user_channel(c(role), ch)
            .and_then(|u| u.get(ch))
            .unwrap_or_else(|| panic!("{role} {ch}"))
    };
    assert_eq!(v("leg.L.panel", "IKFKBlend"), 1.);
    assert_eq!(v("arm.L.panel", "IKFKBlend"), 0.);
    assert_eq!(v("leg.L.panel", "IKStretching"), 0.);
    assert_eq!(v("leg.L.panel", "ShinMaximumTwist"), 0.5);
    assert_eq!(v("arm.L.panel", "ForearmMaximumTwist"), 1.);
    assert_eq!(v("spine.C.panel", "StretchAmount"), 0.);
    assert_eq!(v("neck.C.panel", "IndControllersVisible"), 1.);
    // At rest nothing the rig drives moves.
    for p in r.joints.iter().chain(&r.controllers) {
        let (a, b) = (posed(&e, p.item), e.scene.world_matrix(p.item).unwrap());
        assert!(a.abs_diff_eq(b, 1e-6), "{} moved at rest", p.role);
    }
    // Controllers show in Animate; the foot's pivot helpers never do.
    assert!(!character_rig::hidden_by_context(
        &e.scene,
        c("leg.L.stretch")
    ));
    assert!(!e.scene.item(c("leg.L.bankInner")).unwrap().visible);
}

#[test]
fn the_leg_stretch_controller_lengthens_and_squashes_the_leg() {
    let mut e = built();
    ok(&mut e, "operandi.acs.ikfk limb:leg.L to:fk match:false");
    let (hip, knee, ankle) = (
        joint(&e, "leg.L.thigh"),
        joint(&e, "leg.L.shin"),
        joint(&e, "leg.L.foot"),
    );
    ok(
        &mut e,
        "operandi.acs.controllerScale controller:leg.L.stretch scale:0.5,0.5,1.5",
    );
    let (hip2, knee2, ankle2) = (
        joint(&e, "leg.L.thigh"),
        joint(&e, "leg.L.shin"),
        joint(&e, "leg.L.foot"),
    );
    near(hip2, hip, 1e-9);
    assert!((hip2.distance(knee2) - 1.5 * hip.distance(knee)).abs() < 1e-6);
    assert!((knee2.distance(ankle2) - 1.5 * knee.distance(ankle)).abs() < 1e-6);
    // Thinner: the thigh joint (and its twist joints) squash across.
    let r = rig(&e);
    let (s, ..) = posed(&e, r.joint("leg.L.thigh").unwrap()).to_scale_rotation_translation();
    assert!((s.x - 0.5).abs() < 1e-6 && (s.y - 0.5).abs() < 1e-6, "{s}");
    let (s, ..) = posed(&e, r.joint("leg.L.thighTwist1").unwrap()).to_scale_rotation_translation();
    assert!((s.x - 0.5).abs() < 1e-6, "{s}");
    // One undo step.
    e.dispatch(Command::Undo).unwrap();
    near(joint(&e, "leg.L.foot"), ankle, 1e-9);
    assert!(
        err(
            &mut e,
            "operandi.acs.controllerScale controller:leg.L.stretch scale:0"
        )
        .contains("above 0")
    );
}

#[test]
fn ik_stretching_lets_the_leg_reach_past_its_length() {
    let mut e = built();
    let r = rig(&e);
    let heel = r.controller("leg.L.ikHeel").unwrap();
    // The heel pulled well below the floor: out of reach.
    let item = e.scene.item_mut(heel).unwrap();
    item.transform.translation.y -= 0.4;
    let goal = at(&e, r.controller("leg.L.ikGoal").unwrap());
    assert!(joint(&e, "leg.L.foot").distance(goal) > 0.2);
    ok(
        &mut e,
        "operandi.acs.panelSet panel:leg.L channel:IKStretching value:1",
    );
    near(joint(&e, "leg.L.foot"), goal, 1e-6);
    ok(
        &mut e,
        "operandi.acs.panelSet panel:leg.L channel:IKStretching value:0.5",
    );
    let half = joint(&e, "leg.L.foot");
    assert!(half.distance(goal) > 0.05);
    // Soft IK eases the leg in before it straightens.
    ok(
        &mut e,
        "operandi.acs.panelSet panel:leg.L channel:IKStretching value:0",
    );
    let hard = joint(&e, "leg.L.foot");
    ok(
        &mut e,
        "operandi.acs.panelSet panel:leg.L channel:SoftIK value:0.3",
    );
    assert!(joint(&e, "leg.L.foot").distance(hard) > 1e-3);
    assert!(
        err(
            &mut e,
            "operandi.acs.panelSet panel:leg.L channel:Wobble value:1"
        )
        .contains("IKFKBlend")
    );
    assert!(
        err(
            &mut e,
            "operandi.acs.panelSet panel:tail channel:IKFKBlend value:1"
        )
        .contains("No panel tail")
    );
}

#[test]
fn the_ikfk_blend_channel_is_the_switch() {
    let mut e = built();
    let r = rig(&e);
    let hand = r.joint("arm.L.hand").unwrap();
    let hand0 = at(&e, hand);
    let ik_hand = r.controller("arm.L.ikHand").unwrap();
    e.scene.item_mut(ik_hand).unwrap().transform.translation.y -= 0.1;
    near(at(&e, hand), hand0, 1e-9);
    ok(
        &mut e,
        "operandi.acs.panelSet panel:arm.L channel:IKFKBlend value:1",
    );
    assert!(at(&e, hand).y < hand0.y - 0.05);
    // Animate shows the IK controllers now.
    let fore = r.controller("arm.L.forearm").unwrap();
    assert!(character_rig::hidden_by_context(&e.scene, fore));
    // The switch command sets the channel.
    ok(&mut e, "operandi.acs.ikfk limb:arm.L to:fk");
    let panel = r.controller("arm.L.panel").unwrap();
    let v = e
        .scene
        .animation
        .rig
        .user_channel(panel, "IKFKBlend")
        .unwrap();
    assert_eq!(v.get("IKFKBlend"), Some(0.));
}

#[test]
fn forearm_twist_spreads_from_the_elbow_to_the_wrist() {
    let mut e = built();
    let r = rig(&e);
    let (elbow, wrist) = (joint(&e, "arm.L.forearm"), joint(&e, "arm.L.hand"));
    let axis = (wrist - elbow).normalize();
    let hand_c = r.controller("arm.L.hand").unwrap();
    let j = |e: &Editor, role: &str| rot(posed(e, r.joint(role).unwrap()));
    let before: Vec<DQuat> = [
        "arm.L.forearm",
        "arm.L.forearmTwist1",
        "arm.L.forearmTwist2",
    ]
    .iter()
    .map(|x| j(&e, x))
    .collect();
    turn(&mut e, hand_c, DQuat::from_axis_angle(axis, 0.8));
    let after: Vec<DQuat> = [
        "arm.L.forearm",
        "arm.L.forearmTwist1",
        "arm.L.forearmTwist2",
    ]
    .iter()
    .map(|x| j(&e, x))
    .collect();
    // The forearm joint takes the minimum (0), the twist joints 1/2 and
    // all of the hand's twist.
    assert!(before[0].angle_between(after[0]) < 1e-6);
    assert!((before[1].angle_between(after[1]) - 0.4).abs() < 1e-3);
    assert!((before[2].angle_between(after[2]) - 0.8).abs() < 1e-3);
    // Maximum 0: the twist joints keep still.
    ok(
        &mut e,
        "operandi.acs.panelSet panel:arm.L channel:ForearmMaximumTwist value:0",
    );
    assert!(before[2].angle_between(j(&e, "arm.L.forearmTwist2")) < 1e-6);
    // Auto Twist off: the same.
    ok(
        &mut e,
        "operandi.acs.panelSet panel:arm.L channel:ForearmMaximumTwist value:1",
    );
    ok(
        &mut e,
        "operandi.acs.panelSet panel:arm.L channel:ForearmAutoTwist value:0",
    );
    assert!(before[2].angle_between(j(&e, "arm.L.forearmTwist2")) < 1e-6);
}

#[test]
fn upper_arm_twist_stays_at_the_shoulder() {
    let mut e = built();
    let r = rig(&e);
    let (shoulder, elbow) = (joint(&e, "arm.L.arm"), joint(&e, "arm.L.forearm"));
    let axis = (elbow - shoulder).normalize();
    let arm_c = r.controller("arm.L.arm").unwrap();
    let j = |e: &Editor, role: &str| rot(posed(e, r.joint(role).unwrap()));
    let (a0, t0, f0) = (
        j(&e, "arm.L.arm"),
        j(&e, "arm.L.armTwist2"),
        j(&e, "arm.L.forearm"),
    );
    turn(&mut e, arm_c, DQuat::from_axis_angle(axis, 0.6));
    // Minimum 0: the arm joint doesn't twist; the last twist joint and the
    // forearm take all of it.
    assert!(a0.angle_between(j(&e, "arm.L.arm")) < 1e-6);
    assert!((t0.angle_between(j(&e, "arm.L.armTwist2")) - 0.6).abs() < 1e-3);
    assert!((f0.angle_between(j(&e, "arm.L.forearm")) - 0.6).abs() < 1e-3);
}

#[test]
fn the_ball_banks_the_foot_and_the_twist_and_knee_rings_turn_the_leg() {
    let mut e = built();
    let r = rig(&e);
    let c = |role: &str| r.controller(role).unwrap();
    let ball = c("leg.L.ikBall");
    let ankle0 = joint(&e, "leg.L.foot");
    let inner = at(&e, c("leg.L.bankInner"));
    // Outer edge up: the foot rolls on its inner edge pivot.
    turn(&mut e, ball, DQuat::from_rotation_z(0.3));
    let (_, qi, _) = posed(&e, c("leg.L.bankInner")).to_scale_rotation_translation();
    let (_, qo, _) = posed(&e, c("leg.L.bankOuter")).to_scale_rotation_translation();
    assert!((qi.angle_between(DQuat::IDENTITY) - 0.3).abs() < 1e-6);
    assert!(
        qo.angle_between(qi) < 1e-6,
        "the outer pivot only rides along"
    );
    near(at(&e, c("leg.L.bankInner")), inner, 1e-9);
    let ankle1 = joint(&e, "leg.L.foot");
    assert!(ankle1.distance(ankle0) > 0.01);
    // The other way rolls on the outer edge instead.
    turn(&mut e, ball, DQuat::from_rotation_z(-0.6));
    let (_, qi, _) = posed(&e, c("leg.L.bankInner")).to_scale_rotation_translation();
    assert!(qi.angle_between(DQuat::IDENTITY) < 1e-6);
    turn(&mut e, ball, DQuat::from_rotation_z(0.3));
    near(joint(&e, "leg.L.foot"), ankle0, 1e-6);
    // The twist ring turns the foot about the vertical at the ball.
    let toes0 = joint(&e, "leg.L.footToes");
    turn(&mut e, c("leg.L.footTwist"), DQuat::from_rotation_y(0.4));
    near(joint(&e, "leg.L.footToes"), toes0, 1e-6);
    assert!(joint(&e, "leg.L.foot").distance(ankle0) > 0.01);
    assert!((joint(&e, "leg.L.foot").y - ankle0.y).abs() < 1e-6);
    turn(&mut e, c("leg.L.footTwist"), DQuat::from_rotation_y(-0.4));
    // The knee ring swings the knee about the hip-to-ankle line.
    let knee0 = joint(&e, "leg.L.shin");
    let (hip, ankle) = (joint(&e, "leg.L.thigh"), joint(&e, "leg.L.foot"));
    turn(
        &mut e,
        c("leg.L.kneeOrient"),
        DQuat::from_axis_angle((ankle - hip).normalize(), 0.5),
    );
    let knee1 = joint(&e, "leg.L.shin");
    assert!(knee1.distance(knee0) > 0.02);
    near(joint(&e, "leg.L.foot"), ankle, 1e-6);
    assert!((knee1.distance(hip) - knee0.distance(hip)).abs() < 1e-6);
}

#[test]
fn spine_stretch_lets_the_chest_reach_upper() {
    let mut e = built();
    let r = rig(&e);
    let upper = r.controller(acs3_controllers::UPPER).unwrap();
    let chest0 = joint(&e, "spine.C.chest");
    let low = joint(&e, "spine.C.vertebra1");
    e.scene.item_mut(upper).unwrap().transform.translation.y += 0.2;
    let held = joint(&e, "spine.C.chest");
    // Lengths hold: the chest can't follow all the way up.
    assert!(held.y < chest0.y + 0.15);
    ok(
        &mut e,
        "operandi.acs.panelSet panel:spine channel:StretchAmount value:1",
    );
    let reached = joint(&e, "spine.C.chest");
    near(reached, chest0 + DVec3::new(0., 0.2, 0.), 1e-6);
    assert!(reached.distance(low) > held.distance(low) + 0.02);
}

#[test]
fn panels_hide_a_fingers_or_the_necks_own_controllers() {
    let mut e = built();
    let r = rig(&e);
    let seg = r.controller("index.L.seg2").unwrap();
    let other = r.controller("index.R.seg2").unwrap();
    assert!(!character_rig::hidden_by_context(&e.scene, seg));
    ok(
        &mut e,
        "operandi.acs.panelSet panel:index.L channel:IndControllersVisible value:false",
    );
    assert!(character_rig::hidden_by_context(&e.scene, seg));
    assert!(!character_rig::hidden_by_context(&e.scene, other));
    let panel = r.controller("index.L.panel").unwrap();
    assert!(!character_rig::hidden_by_context(&e.scene, panel));
    ok(
        &mut e,
        "operandi.acs.panelSet panel:neck channel:IndControllersVisible value:0",
    );
    assert!(character_rig::hidden_by_context(
        &e.scene,
        r.controller("neck.C.seg1").unwrap()
    ));
    assert!(acs3_panels::is_role("neck.C.panel") && acs3_stretch::is_role("neck.C.stretch"));
}

#[test]
fn root_stretch_scales_the_whole_character_and_head_stretch_the_head() {
    let mut e = built();
    let head0 = joint(&e, "head.C.base");
    let foot0 = joint(&e, "leg.L.foot");
    ok(
        &mut e,
        "operandi.acs.controllerScale controller:root.C.stretch scale:2",
    );
    near(joint(&e, "head.C.base"), head0 * 2., 1e-6);
    near(joint(&e, "leg.L.foot"), foot0 * 2., 1e-6);
    // The Root Stretch controller itself keeps its own size.
    let r = rig(&e);
    let (s, ..) =
        posed(&e, r.controller("root.C.stretch").unwrap()).to_scale_rotation_translation();
    near(s, DVec3::splat(2.), 1e-9);
    e.dispatch(Command::Undo).unwrap();
    ok(
        &mut e,
        "operandi.acs.controllerScale controller:head.C.stretch scale:1.5",
    );
    let (s, ..) = posed(&e, r.joint("head.C.base").unwrap()).to_scale_rotation_translation();
    near(s, DVec3::splat(1.5), 1e-6);
    near(joint(&e, "head.C.base"), head0, 1e-9);
}

#[test]
fn rebuild_keeps_ids_and_channel_values_and_saves() {
    let mut e = built();
    let r = rig(&e);
    ok(
        &mut e,
        "operandi.acs.panelSet panel:leg.R channel:IKStretching value:0.7",
    );
    ok(
        &mut e,
        "operandi.acs.controllerScale controller:arm.L.stretch scale:1,1,1.2",
    );
    let n = e.scene.animation.rig.pieces.len();
    ok(&mut e, "operandi.acs.context context:guide");
    ok(&mut e, "operandi.acs.build");
    ok(&mut e, "operandi.acs.context context:animate");
    let r2 = rig(&e);
    for role in [
        "leg.R.panel",
        "arm.L.stretch",
        "leg.L.footTwist",
        "spine.C.panel",
    ] {
        assert_eq!(r2.controller(role), r.controller(role), "{role}");
    }
    assert_eq!(e.scene.animation.rig.pieces.len(), n);
    let panel = r2.controller("leg.R.panel").unwrap();
    let v = e
        .scene
        .animation
        .rig
        .user_channel(panel, "IKStretching")
        .unwrap();
    assert_eq!(v.get("IKStretching"), Some(0.7));
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back.character_rigs(), e.scene.character_rigs());
    assert_eq!(back.animation.rig.pieces, e.scene.animation.rig.pieces);
    assert_eq!(back.animation.rig.user, e.scene.animation.rig.user);
    for p in &r2.joints {
        near(
            rig_commands::evaluated_world(&back, p.item)
                .w_axis
                .truncate(),
            at(&e, p.item),
            1e-9,
        );
    }
}
