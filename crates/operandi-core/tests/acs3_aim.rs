//! ACS3 port leftovers batch 2 (`acs3_aim.rs`): head and eye targets, the
//! EyesController, and shoulder targets.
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

fn joint(e: &Editor, role: &str) -> u64 {
    rig(e)
        .joint(role)
        .unwrap_or_else(|| panic!("no joint {role}"))
}

fn set(e: &mut Editor, panel: &str, channel: &str, v: f64) {
    ok(
        e,
        &format!("operandi.acs.panelSet panel:{panel} channel:{channel} value:{v}"),
    );
}

fn nudge(e: &mut Editor, role: &str, by: DVec3) {
    ok(
        e,
        &format!(
            "operandi.acs.controllerMove controller:{role} offset:{},{},{}",
            by.x, by.y, by.z
        ),
    );
}

/// How far the head's bone (base to tip) is from pointing at `target`.
fn head_miss(e: &Editor, target: DVec3) -> f64 {
    let (b, t) = (
        at(e, joint(e, "head.C.base")),
        at(e, joint(e, "head.C.tip")),
    );
    (t - b).normalize().angle_between((target - b).normalize())
}

#[test]
fn build_makes_the_aim_controllers_and_panels_at_rest() {
    let e = built();
    let name = |role: &str| e.scene.item(ctrl(&e, role)).unwrap().name.clone();
    for (role, n) in [
        ("head.C.target", "Head_TargetMain (Ctrl)"),
        ("head.C.targetBank", "Head_TargetBank (Ctrl)"),
        ("head.C.aimUp", "Head_AimUpVector (Ctrl)"),
        ("eyes.C.main", "EyesController_FKMain (Ctrl)"),
        ("eyes.C.target", "EyesController_TargetMain (Ctrl)"),
        ("eyes.C.panel", "EyesController_Panel (Ctrl)"),
        ("shoulder.L.target", "Left.Shoulder_Target (Ctrl)"),
        ("shoulder.R.aimUp", "Right.Shoulder_UpVector (Ctrl)"),
        ("shoulder.R.targetBank", "Right.Shoulder_Extra (Ctrl)"),
        ("shoulder.L.panel", "Left.Shoulder_Panel (Ctrl)"),
    ] {
        assert_eq!(name(role), n);
    }
    let r = rig(&e);
    let look = |role: &str| acs3_controllers::look(&r, role).unwrap().shape;
    assert_eq!(look("head.C.target"), acs3_controllers::Shape::Plane);
    assert_eq!(look("eyes.C.main"), acs3_controllers::Shape::Pyramid);
    for p in r.joints.iter().chain(&r.controllers) {
        let (a, b) = (posed(&e, p.item), e.scene.world_matrix(p.item).unwrap());
        assert!(a.abs_diff_eq(b, 1e-6), "{} moved at rest", p.role);
    }
}

#[test]
fn targeting_turns_the_head_to_look_at_its_target() {
    let mut e = built();
    let target = ctrl(&e, "head.C.target");
    let head_q = rot(posed(&e, joint(&e, "head.C.base")));
    nudge(&mut e, "head.C.target", DVec3::new(0.3, 0.2, 0.));
    // FK: the head doesn't follow.
    assert!(rot(posed(&e, joint(&e, "head.C.base"))).angle_between(head_q) < 1e-9);
    set(&mut e, "head", "Targeting", 1.);
    assert!(head_miss(&e, at(&e, target)) < 1e-6);
    // Stepped Blending: half way stays FK; without it, half way turns.
    set(&mut e, "head", "Targeting", 0.5);
    let half = rot(posed(&e, joint(&e, "head.C.base"))).angle_between(head_q);
    assert!(half > 0.05);
    set(&mut e, "head", "SteppedBlending", 1.);
    assert!(rot(posed(&e, joint(&e, "head.C.base"))).angle_between(head_q) < 1e-9);
}

#[test]
fn the_bank_rolls_the_head_about_its_aim() {
    let mut e = built();
    set(&mut e, "head", "Targeting", 1.);
    let target = ctrl(&e, "head.C.target");
    let q0 = rot(posed(&e, joint(&e, "head.C.base")));
    ok(
        &mut e,
        "operandi.acs.controllerTurn controller:head.C.targetBank axis:0,0,1 angle:0.4",
    );
    let q1 = rot(posed(&e, joint(&e, "head.C.base")));
    assert!((q1.angle_between(q0) - 0.4).abs() < 1e-3);
    assert!(head_miss(&e, at(&e, target)) < 1e-6);
}

#[test]
fn pin_and_stretch_put_the_heads_tip_on_the_target() {
    let mut e = built();
    let target = ctrl(&e, "head.C.target");
    set(&mut e, "head", "Targeting", 1.);
    set(&mut e, "head", "PinToTarget", 1.);
    near(at(&e, joint(&e, "head.C.tip")), at(&e, target), 1e-6);
    set(&mut e, "head", "PinToTarget", 0.);
    let base = at(&e, joint(&e, "head.C.base"));
    set(&mut e, "head", "TargetStretchAmount", 1.);
    // The head stays put and grows to reach the target.
    near(at(&e, joint(&e, "head.C.base")), base, 1e-9);
    let (s, ..) = posed(&e, joint(&e, "head.C.base")).to_scale_rotation_translation();
    assert!(s.max_element() > 2.);
}

#[test]
fn the_eyes_controller_turns_both_eyeballs_and_can_target() {
    let mut e = built();
    let (l, r) = (ctrl(&e, "eyeball.L.main"), ctrl(&e, "eyeball.R.main"));
    let (l0, r0) = (rot(posed(&e, l)), rot(posed(&e, r)));
    let (lp, rp) = (at(&e, l), at(&e, r));
    ok(
        &mut e,
        "operandi.acs.controllerTurn controller:eyes.C.main axis:0,1,0 angle:0.3",
    );
    assert!((rot(posed(&e, l)).angle_between(l0) - 0.3).abs() < 1e-6);
    assert!((rot(posed(&e, r)).angle_between(r0) - 0.3).abs() < 1e-6);
    // The eyeballs stay in their sockets.
    near(at(&e, l), lp, 1e-9);
    near(at(&e, r), rp, 1e-9);
    e.dispatch(Command::Undo).unwrap();
    // Targeting: the eyes look at their target wherever it goes.
    set(&mut e, "eyes", "Targeting", 1.);
    nudge(&mut e, "eyes.C.target", DVec3::new(0.2, 0., 0.));
    let eyes = ctrl(&e, "eyes.C.main");
    let fwd = rot(posed(&e, eyes)) * DVec3::Z;
    let to = (at(&e, ctrl(&e, "eyes.C.target")) - at(&e, eyes)).normalize();
    assert!(fwd.angle_between(to) < 1e-3, "{}", fwd.angle_between(to));
    assert!(rot(posed(&e, l)).angle_between(l0) > 0.1);
}

#[test]
fn a_shoulder_aims_at_its_target_and_the_arm_follows_a_stretch() {
    let mut e = built();
    let arm = ctrl(&e, "arm.L.arm");
    let arm0 = at(&e, arm);
    nudge(&mut e, "shoulder.L.target", DVec3::new(0., 0.1, 0.));
    // Targeting 0 (the default here): the shoulder stays FK.
    near(at(&e, arm), arm0, 1e-9);
    set(&mut e, "shoulder.L", "Targeting", 1.);
    let base = at(&e, joint(&e, "shoulder.L.base"));
    let target = at(&e, ctrl(&e, "shoulder.L.target"));
    let tip = at(&e, joint(&e, "shoulder.L.tip"));
    assert!((tip - base).angle_between(target - base) < 1e-6);
    assert!(at(&e, arm).y > arm0.y + 0.05);
    set(&mut e, "shoulder.L", "AutoStretchAmount", 1.);
    near(at(&e, arm), target, 1e-9);
}

#[test]
fn rebuild_and_save_keep_the_aims() {
    let mut e = built();
    set(&mut e, "head", "Targeting", 1.);
    nudge(&mut e, "head.C.target", DVec3::new(0.1, 0., 0.));
    let n = e.scene.animation.rig.pieces.len();
    let ids: Vec<u64> = ["head.C.target", "eyes.C.main", "shoulder.R.target"]
        .iter()
        .map(|r| ctrl(&e, r))
        .collect();
    ok(&mut e, "operandi.acs.context context:guide");
    ok(&mut e, "operandi.acs.build");
    ok(&mut e, "operandi.acs.context context:animate");
    assert_eq!(e.scene.animation.rig.pieces.len(), n);
    let again: Vec<u64> = ["head.C.target", "eyes.C.main", "shoulder.R.target"]
        .iter()
        .map(|r| ctrl(&e, r))
        .collect();
    assert_eq!(ids, again);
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
