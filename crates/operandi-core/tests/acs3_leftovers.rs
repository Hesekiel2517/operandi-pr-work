//! ACS3 port leftovers batch 1 (`acs3_isolate.rs`, `acs3_panels.rs`,
//! `acs3_twist.rs`, `acs3_stretch.rs`): Isolate Orientation, Auto Stepped
//! Blending, Manual Twist, the Head and Base panels, the arm's Soft IK and
//! the shoulder, hand, finger, jaw and eyeball stretch controllers.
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

fn rot(m: DMat4) -> DQuat {
    m.to_scale_rotation_translation().1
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

fn ctrl(e: &Editor, role: &str) -> u64 {
    rig(e)
        .controller(role)
        .unwrap_or_else(|| panic!("no controller {role}"))
}

fn value(e: &Editor, role: &str, ch: &str) -> f64 {
    e.scene
        .animation
        .rig
        .user_channel(ctrl(e, role), ch)
        .and_then(|u| u.get(ch))
        .unwrap_or_else(|| panic!("{role} {ch}"))
}

#[test]
fn build_makes_the_new_panels_channels_and_stretch_controllers_at_rest() {
    let e = built();
    let name = |role: &str| e.scene.item(ctrl(&e, role)).unwrap().name.clone();
    for (role, n) in [
        ("head.C.panel", "Head_Panel (Ctrl)"),
        ("base.C.panel", "Base_Panel (Ctrl)"),
        ("shoulder.L.stretch", "Left.Shoulder_Stretch (Ctrl)"),
        ("arm.R.handStretch", "Right.Arm_HandStretch (Ctrl)"),
        ("index.L.stretch", "Left.Index_Stretch (Ctrl)"),
        ("thumb.R.stretch", "Right.Thumb_Stretch (Ctrl)"),
        ("jaw.C.stretch", "Jaw_Stretch (Ctrl)"),
        ("eyeball.L.stretch", "Left.Eyeball_Stretch (Ctrl)"),
    ] {
        assert_eq!(name(role), n);
    }
    // ACS3's channels and defaults (Soft IK on the arm too).
    for (role, ch, v) in [
        ("leg.L.panel", "AutoSteppedBlending", 1.),
        ("arm.R.panel", "AutoSteppedBlending", 1.),
        ("arm.R.panel", "SoftIK", 0.),
        ("leg.L.panel", "IsolateOrientation", 0.),
        ("arm.L.panel", "IsolateOrientation", 0.),
        ("spine.C.panel", "IsolateOrientation", 0.),
        ("neck.C.panel", "IsolateOrientation", 0.),
        ("head.C.panel", "IsolateOrientation", 0.),
        ("middle.R.panel", "IsolateOrientation", 0.),
        ("leg.L.panel", "ThighManualTwist", 0.),
        ("arm.L.panel", "ForearmManualTwist", 0.),
        ("base.C.panel", "CycleMode", 0.),
    ] {
        assert_eq!(value(&e, role, ch), v, "{role} {ch}");
    }
    // Nothing moves at rest.
    let r = rig(&e);
    for p in r.joints.iter().chain(&r.controllers) {
        let (a, b) = (posed(&e, p.item), e.scene.world_matrix(p.item).unwrap());
        assert!(a.abs_diff_eq(b, 1e-6), "{} moved at rest", p.role);
    }
}

#[test]
fn isolate_orientation_keeps_the_arm_turned_with_the_rig_not_the_shoulder() {
    let mut e = built();
    let arm = ctrl(&e, "arm.L.arm");
    let q0 = rot(posed(&e, arm));
    ok(
        &mut e,
        "operandi.acs.controllerTurn controller:shoulder.L.base axis:0,0,1 angle:0.5",
    );
    let turned = rot(posed(&e, arm));
    assert!((turned.angle_between(q0) - 0.5).abs() < 1e-6);
    let p_turned = at(&e, arm);
    ok(
        &mut e,
        "operandi.acs.panelSet panel:arm.L channel:IsolateOrientation value:1",
    );
    // The arm keeps the rig's turn, but still hangs from the shoulder.
    assert!(rot(posed(&e, arm)).angle_between(q0) < 1e-6);
    near(at(&e, arm), p_turned, 1e-9);
    ok(
        &mut e,
        "operandi.acs.panelSet panel:arm.L channel:IsolateOrientation value:0.5",
    );
    assert!((rot(posed(&e, arm)).angle_between(q0) - 0.25).abs() < 1e-6);
    // Its own turn still applies on top: the turn command lands exactly.
    let q_half = rot(posed(&e, arm));
    ok(
        &mut e,
        "operandi.acs.controllerTurn controller:arm.L.arm axis:1,0,0 angle:0.3",
    );
    let want = DQuat::from_axis_angle(DVec3::X, 0.3) * q_half;
    assert!(rot(posed(&e, arm)).angle_between(want) < 1e-6);
}

#[test]
fn isolate_orientation_works_on_the_neck_and_fingers() {
    let mut e = built();
    let seg = ctrl(&e, "neck.C.seg1");
    let finger = ctrl(&e, "index.R.seg1");
    let (n0, f0) = (rot(posed(&e, seg)), rot(posed(&e, finger)));
    ok(
        &mut e,
        "operandi.acs.controllerTurn controller:spine.C.chest axis:0,1,0 angle:0.4",
    );
    ok(
        &mut e,
        "operandi.acs.controllerTurn controller:arm.R.hand axis:0,1,0 angle:0.4",
    );
    assert!(rot(posed(&e, seg)).angle_between(n0) > 0.3);
    assert!(rot(posed(&e, finger)).angle_between(f0) > 0.3);
    ok(
        &mut e,
        "operandi.acs.panelSet panel:neck channel:IsolateOrientation value:1",
    );
    ok(
        &mut e,
        "operandi.acs.panelSet panel:index.R channel:IsolateOrientation value:1",
    );
    assert!(rot(posed(&e, seg)).angle_between(n0) < 1e-6);
    assert!(rot(posed(&e, finger)).angle_between(f0) < 1e-6);
}

#[test]
fn auto_stepped_blending_holds_fk_until_the_blend_is_full() {
    let mut e = built();
    let r = rig(&e);
    let hand = r.joint("arm.L.hand").unwrap();
    let hand0 = at(&e, hand);
    let ik_hand = r.controller("arm.L.ikHand").unwrap();
    e.scene.item_mut(ik_hand).unwrap().transform.translation.y -= 0.1;
    ok(
        &mut e,
        "operandi.acs.panelSet panel:arm.L channel:IKFKBlend value:0.5",
    );
    // Stepped (ACS3's default): half way is still FK.
    near(at(&e, hand), hand0, 1e-9);
    ok(
        &mut e,
        "operandi.acs.panelSet panel:arm.L channel:AutoSteppedBlending value:0",
    );
    let half = at(&e, hand);
    assert!(half.y < hand0.y - 0.01);
    ok(
        &mut e,
        "operandi.acs.panelSet panel:arm.L channel:IKFKBlend value:1",
    );
    assert!(at(&e, hand).y < half.y - 0.01);
}

#[test]
fn manual_twist_spreads_along_the_forearm_without_turning_the_hand() {
    let mut e = built();
    let r = rig(&e);
    let j = |e: &Editor, role: &str| rot(posed(e, r.joint(role).unwrap()));
    let roles = [
        "arm.L.forearm",
        "arm.L.forearmTwist1",
        "arm.L.forearmTwist2",
    ];
    let before: Vec<DQuat> = roles.iter().map(|x| j(&e, x)).collect();
    let hand0 = j(&e, "arm.L.hand");
    ok(
        &mut e,
        "operandi.acs.panelSet panel:arm.L channel:ForearmManualTwist value:0.6",
    );
    let after: Vec<DQuat> = roles.iter().map(|x| j(&e, x)).collect();
    assert!(before[0].angle_between(after[0]) < 1e-6);
    assert!((before[1].angle_between(after[1]) - 0.3).abs() < 1e-3);
    assert!((before[2].angle_between(after[2]) - 0.6).abs() < 1e-3);
    assert!(hand0.angle_between(j(&e, "arm.L.hand")) < 1e-6);
    // Auto Twist off doesn't stop it.
    ok(
        &mut e,
        "operandi.acs.panelSet panel:arm.L channel:ForearmAutoTwist value:0",
    );
    assert!((before[2].angle_between(j(&e, "arm.L.forearmTwist2")) - 0.6).abs() < 1e-3);
}

#[test]
fn the_new_stretch_controllers_scale_their_parts() {
    let mut e = built();
    let r = rig(&e);
    let jaw = r.joint("jaw.C.main").unwrap();
    let jaw_at = at(&e, jaw);
    ok(
        &mut e,
        "operandi.acs.controllerScale controller:jaw.C.stretch scale:1.5",
    );
    let (s, _, t) = posed(&e, jaw).to_scale_rotation_translation();
    near(s, DVec3::splat(1.5), 1e-6);
    near(t, jaw_at, 1e-9);
    // A finger's Z lengthens it: its second and third segments move out.
    let (s1, s3) = (
        r.joint("index.L.seg1").unwrap(),
        r.joint("index.L.seg3").unwrap(),
    );
    let len0 = at(&e, s1).distance(at(&e, s3));
    ok(
        &mut e,
        "operandi.acs.controllerScale controller:index.L.stretch scale:1,1,1.5",
    );
    assert!((at(&e, s1).distance(at(&e, s3)) - 1.5 * len0).abs() < 1e-6);
    // The shoulder's Z moves the arm out along the collarbone.
    let (sh, arm) = (
        r.joint("shoulder.R.base").unwrap(),
        r.joint("arm.R.arm").unwrap(),
    );
    let d0 = at(&e, sh).distance(at(&e, arm));
    ok(
        &mut e,
        "operandi.acs.controllerScale controller:shoulder.R.stretch scale:1,1,2",
    );
    assert!((at(&e, sh).distance(at(&e, arm)) - 2. * d0).abs() < 1e-6);
}

#[test]
fn rebuild_and_save_keep_the_new_wiring() {
    let mut e = built();
    ok(
        &mut e,
        "operandi.acs.panelSet panel:leg.R channel:IsolateOrientation value:0.4",
    );
    ok(
        &mut e,
        "operandi.acs.panelSet panel:leg.R channel:ThighManualTwist value:0.2",
    );
    let n = e.scene.animation.rig.pieces.len();
    let r = rig(&e);
    ok(&mut e, "operandi.acs.context context:guide");
    ok(&mut e, "operandi.acs.build");
    ok(&mut e, "operandi.acs.context context:animate");
    assert_eq!(e.scene.animation.rig.pieces.len(), n);
    assert_eq!(
        rig(&e).controller("head.C.panel"),
        r.controller("head.C.panel")
    );
    assert_eq!(value(&e, "leg.R.panel", "IsolateOrientation"), 0.4);
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back.animation.rig.pieces, e.scene.animation.rig.pieces);
    for p in &rig(&e).joints {
        assert!(
            rig_commands::evaluated_world(&back, p.item).abs_diff_eq(posed(&e, p.item), 1e-9),
            "{}",
            p.role
        );
    }
}
