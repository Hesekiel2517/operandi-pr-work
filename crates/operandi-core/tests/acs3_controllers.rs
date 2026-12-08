//! ACS3 port phase 2 step 1 (`acs3_controllers.rs`): the ACS3 Biped's FK
//! controllers, made by Build Skeleton; joints follow them; Animate shows
//! them in place of the joints.
use glam::{DMat4, DVec3};
use operandi_core::character_rig::{self, CharacterRig, RigContext};
use operandi_core::*;
use serde_json::Value;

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

/// The world matrix item `id` ends up at once the rig evaluates.
fn posed(e: &Editor, id: u64) -> DMat4 {
    rig_commands::evaluated_world(&e.scene, id)
}

fn near(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 1e-6, "{a} vs {b}");
}

fn built() -> Editor {
    let mut e = Editor::default();
    ok(&mut e, "operandi.acs.rigAdd height:2");
    ok(&mut e, "operandi.acs.build");
    e
}

/// Centre 13 (root, spine Lower and Upper, hips, 3 vertebra and the
/// chest Tweaks, neck, head, jaw, 2 eyeballs) and 23 a side (shoulder,
/// arm, forearm, hand, 15 finger segments, thigh, shin, foot, toes).
/// Plus the IK controllers and helpers of acs3_ik.rs (13 a side), the
/// stretch controllers of acs3_stretch.rs (2 a side, 5 centre) and the
/// panels of acs3_panels.rs (7 a side, 2 centre). Leftovers batch 1: 8
/// stretch controllers a side (shoulder, hand, 5 fingers, eyeball), the
/// jaw's, and the Head and Base panels. Batch 2: head, eyes and 2
/// shoulder targets (3 each), the EyesController and Eyes and Shoulder panels.
/// Batch 2b: Base_Main.
const CONTROLLERS: usize = 59 + 26 + 9 + 16 + 19 + 16 + 1;

#[test]
fn build_makes_fk_controllers_that_the_joints_follow() {
    let e = built();
    let r = rig(&e);
    assert_eq!(r.controllers.len(), CONTROLLERS);
    let c = |role: &str| r.controller(role).unwrap_or_else(|| panic!("{role}"));
    let parent = |id: u64| e.scene.item(id).unwrap().parent;
    let name = |id: u64| e.scene.item(id).unwrap().name.clone();
    // ACS3's names and FK chains.
    assert_eq!(name(c("arm.L.forearm")), "Left.Arm_Forearm (Ctrl)");
    assert_eq!(name(c("spine.C.root")), "Spine_Hips (Ctrl)");
    assert_eq!(parent(c("arm.L.forearm")), Some(c("arm.L.arm")));
    assert_eq!(parent(c("leg.R.thigh")), Some(c("spine.C.root")));
    assert_eq!(parent(c("index.L.seg1")), Some(c("arm.L.hand")));
    // The Root hangs from the Base (leftovers batch 2b), the Base from the
    // controllers' group.
    assert_eq!(parent(c("root.C.main")), Some(c("base.C.main")));
    assert_eq!(parent(c("base.C.main")), r.controllers_group);
    assert_eq!(parent(r.controllers_group.unwrap()), Some(r.root));
    // The Root controller sits on the ground under the rig; the others on
    // their joints, turned like them.
    near(posed(&e, c("root.C.main")).w_axis.truncate(), DVec3::ZERO);
    for p in &r.controllers {
        // Root on the ground; the spine's Lower and Upper drive no joint
        // (acs3_spline_spine.rs tests them).
        // The IK, stretch and panel controllers (acs3_ik.rs,
        // acs3_stretch.rs, acs3_panels.rs, acs3_aim.rs) drive no joint either.
        if ["root.C.main", "spine.C.lower", "spine.C.upper"].contains(&p.role.as_str())
            || acs3_controllers::built_elsewhere(&p.role)
        {
            continue;
        }
        let j = r.joint(&p.role).unwrap();
        let (cm, jm) = (
            e.scene.world_matrix(p.item).unwrap(),
            e.scene.world_matrix(j).unwrap(),
        );
        near(cm.w_axis.truncate(), jm.w_axis.truncate());
        near(
            cm.z_axis.truncate().normalize(),
            jm.z_axis.truncate().normalize(),
        );
    }
    // At rest the constraints leave every joint where Build put it.
    for p in &r.joints {
        let (a, b) = (posed(&e, p.item), e.scene.world_matrix(p.item).unwrap());
        assert!(a.abs_diff_eq(b, 1e-9), "{} moved at rest", p.role);
    }
    // Twist and tip joints have no controller.
    assert!(r.controller("arm.L.armTwist1").is_none());
    assert!(r.controller("spine.C.chestTip").is_none());
}

#[test]
fn animate_shows_controllers_in_place_of_joints() {
    let mut e = built();
    let r = rig(&e);
    // An FK arm controller (the legs start IK, so their FK rings hide in
    // Animate: acs3_ikfk.rs).
    let (ctrl, joint) = (
        r.controller("arm.L.forearm").unwrap(),
        r.joint("arm.L.forearm").unwrap(),
    );
    assert!(
        character_rig::hidden_by_context(&e.scene, ctrl),
        "Guide hides controllers"
    );
    ok(&mut e, "operandi.acs.context context:form");
    assert!(character_rig::hidden_by_context(&e.scene, ctrl));
    assert!(!character_rig::hidden_by_context(&e.scene, joint));
    ok(&mut e, "operandi.acs.context context:animate");
    assert_eq!(rig(&e).context, RigContext::Animate);
    assert!(!character_rig::hidden_by_context(&e.scene, ctrl));
    assert!(character_rig::hidden_by_context(&e.scene, joint));
}

#[test]
fn turning_a_controller_bends_its_chain_and_undoes() {
    let mut e = built();
    ok(&mut e, "operandi.acs.context context:animate");
    let r = rig(&e);
    let hand = r.joint("arm.L.hand").unwrap();
    let elbow = posed(&e, r.joint("arm.L.forearm").unwrap())
        .w_axis
        .truncate();
    let before = posed(&e, hand).w_axis.truncate();
    ok(
        &mut e,
        "operandi.acs.controllerTurn controller:arm.L.forearm axis:0,0,1 angle:1.5707963267948966",
    );
    let after = posed(&e, hand).w_axis.truncate();
    // The hand swings 90 degrees about the elbow's Z axis.
    let (a, b) = (before - elbow, after - elbow);
    near(
        glam::DQuat::from_rotation_z(std::f64::consts::FRAC_PI_2) * a,
        b,
    );
    // The upper arm stays.
    let arm = r.joint("arm.L.arm").unwrap();
    near(
        posed(&e, arm).w_axis.truncate(),
        e.scene.world_matrix(arm).unwrap().w_axis.truncate(),
    );
    e.dispatch(Command::Undo).unwrap();
    near(posed(&e, hand).w_axis.truncate(), before);
    // By id too; a guide isn't a controller.
    let id = r.controller("leg.R.foot").unwrap();
    ok(
        &mut e,
        &format!("operandi.acs.controllerTurn controller:{id} angle:0.2"),
    );
    let g = r.guide("leg.R.foot").unwrap();
    assert!(
        err(
            &mut e,
            &format!("operandi.acs.controllerTurn controller:{g} angle:0.2")
        )
        .contains("isn't one of the rig's controllers")
    );
    assert!(
        err(
            &mut e,
            "operandi.acs.controllerTurn controller:arm.L.armTwist1 angle:0.2"
        )
        .contains("No controller for")
    );
}

#[test]
fn rebuild_keeps_controllers_and_follows_the_counts() {
    let mut e = built();
    let r = rig(&e);
    let shin = r.controller("leg.L.shin").unwrap();
    ok(
        &mut e,
        "operandi.acs.guideMove guide:leg.L.shin position:0.2,0.6,0.05",
    );
    ok(&mut e, "operandi.acs.build");
    let r2 = rig(&e);
    assert_eq!(r2.controller("leg.L.shin"), Some(shin));
    near(
        e.scene.world_matrix(shin).unwrap().w_axis.truncate(),
        DVec3::new(0.2, 0.6, 0.05),
    );
    near(
        posed(&e, r2.joint("leg.L.shin").unwrap()).w_axis.truncate(),
        DVec3::new(0.2, 0.6, 0.05),
    );
    ok(&mut e, "operandi.acs.options spine:2");
    let r3 = rig(&e);
    assert_eq!(r3.controllers.len(), CONTROLLERS - 1);
    assert!(r3.controller("spine.C.vertebra3").is_none());
    ok(&mut e, "operandi.acs.options spine:4 neck:2");
    assert_eq!(rig(&e).controllers.len(), CONTROLLERS + 2);
    assert!(rig(&e).controller("neck.C.seg2").is_some());
}

#[test]
fn controllers_save_as_native_76_and_the_simple_biped_has_none() {
    let e = built();
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    // 80 with the spline spine (acs3_spline_spine.rs).
    assert_eq!(doc["version"], 80);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.character_rigs(), e.scene.character_rigs());
    let mut old = doc.clone();
    old["version"] = 75.into();
    let msg = persistence::decode(&serde_json::to_vec(&old).unwrap()).unwrap_err();
    assert!(msg.contains("version 80"), "{msg}");
    // Without the spline spine's items a scene is still 76.
    let mut plain = e.scene.clone();
    plain.animation.rig.characters[0].spine_rig.clear();
    let doc: Value = serde_json::from_slice(&persistence::encode(&plain).unwrap()).unwrap();
    assert_eq!(doc["version"], 76);
    let mut old = doc.clone();
    old["version"] = 75.into();
    let msg = persistence::decode(&serde_json::to_vec(&old).unwrap()).unwrap_err();
    assert!(msg.contains("version 76"), "{msg}");
    let mut s = Editor::default();
    ok(&mut s, "operandi.acs.rigAdd preset:simpleBiped");
    ok(&mut s, "operandi.acs.build");
    assert!(rig(&s).controllers.is_empty());
}
