//! ACS3 port phase 2 step 4 (`acs3_ikfk.rs`): an arm or leg switches
//! between IK and FK, matching so the pose doesn't jump; Animate shows
//! the active mode's controllers.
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

fn at(e: &Editor, id: u64) -> DVec3 {
    rig_commands::evaluated_world(&e.scene, id)
        .w_axis
        .truncate()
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

fn nudge(e: &mut Editor, id: u64, by: DVec3) {
    let parent = e.scene.item(id).unwrap().parent;
    let pw = parent.map_or(DMat4::IDENTITY, |p| e.scene.world_matrix(p).unwrap());
    let local = pw.inverse().transform_vector3(by);
    e.scene.item_mut(id).unwrap().transform.translation += local;
}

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

fn hidden(e: &Editor, id: u64) -> bool {
    character_rig::hidden_by_context(&e.scene, id)
}

/// The world places of a limb's joints.
fn pose(e: &Editor, roles: &[&str]) -> Vec<DVec3> {
    let r = rig(e);
    roles.iter().map(|x| at(e, r.joint(x).unwrap())).collect()
}

const ARM: [&str; 3] = ["arm.L.arm", "arm.L.forearm", "arm.L.hand"];
const LEG: [&str; 4] = ["leg.L.thigh", "leg.L.shin", "leg.L.foot", "leg.L.footToes"];

#[test]
fn an_fk_arm_switches_to_ik_without_moving_and_shows_its_ik_controllers() {
    let mut e = built();
    let r = rig(&e);
    let (fore, ik_hand) = (
        r.controller("arm.L.forearm").unwrap(),
        r.controller("arm.L.ikHand").unwrap(),
    );
    assert!(
        !hidden(&e, fore) && hidden(&e, ik_hand),
        "the arm starts FK"
    );
    // Bend the FK arm, then switch: nothing moves.
    turn(&mut e, fore, DQuat::from_rotation_z(0.8));
    let before = pose(&e, &ARM);
    let steps = e.history.undo.len();
    e.scene.select_item(Some(fore));
    ok(&mut e, "operandi.acs.ikfk to:toggle");
    assert_eq!(e.history.undo.len(), steps + 1);
    for (a, b) in pose(&e, &ARM).into_iter().zip(&before) {
        near(a, *b, 1e-6);
    }
    assert!(hidden(&e, fore) && !hidden(&e, ik_hand), "now IK");
    // The IK hand drives it.
    nudge(&mut e, ik_hand, DVec3::new(0., 0.05, 0.05));
    near(
        pose(&e, &ARM)[2],
        before[2] + DVec3::new(0., 0.05, 0.05),
        1e-6,
    );
    // Undo puts the switch back.
    nudge(&mut e, ik_hand, DVec3::new(0., -0.05, -0.05));
    e.dispatch(Command::Undo).unwrap();
    assert!(!hidden(&e, fore));
    for (a, b) in pose(&e, &ARM).into_iter().zip(&before) {
        near(a, *b, 1e-6);
    }
}

#[test]
fn an_ik_leg_switches_to_fk_and_back_holding_its_pose() {
    let mut e = built();
    let r = rig(&e);
    let heel = r.controller("leg.L.ikHeel").unwrap();
    nudge(&mut e, heel, DVec3::new(0.05, 0.35, 0.2));
    turn(
        &mut e,
        r.controller("leg.L.ikBall").unwrap(),
        DQuat::from_rotation_x(0.3),
    );
    let ik_pose = pose(&e, &LEG);
    ok(&mut e, "operandi.acs.ikfk limb:leg.L to:fk");
    for (a, b) in pose(&e, &LEG).into_iter().zip(&ik_pose) {
        near(a, *b, 1e-6);
    }
    let shin = r.controller("leg.L.shin").unwrap();
    assert!(!hidden(&e, shin) && hidden(&e, heel));
    // Now FK: the shin controller bends the leg.
    turn(&mut e, shin, DQuat::from_rotation_x(-0.4));
    let fk_pose = pose(&e, &LEG);
    assert!(fk_pose[2].distance(ik_pose[2]) > 0.05);
    // Back to IK: the reverse foot comes to the FK foot.
    ok(&mut e, "operandi.acs.ikfk limb:leg.L to:ik");
    for (a, b) in pose(&e, &LEG).into_iter().zip(&fk_pose) {
        near(a, *b, 1e-5);
    }
    assert!(hidden(&e, shin) && !hidden(&e, heel));
}

#[test]
fn without_matching_the_limb_jumps_to_the_other_mode() {
    let mut e = built();
    let r = rig(&e);
    nudge(
        &mut e,
        r.controller("leg.R.ikHeel").unwrap(),
        DVec3::new(0., 0.3, 0.),
    );
    let ik_pose = pose(&e, &["leg.R.foot"]);
    ok(&mut e, "operandi.acs.ikfk limb:leg.R to:fk match:false");
    // FK rest: the foot drops back down.
    assert!(pose(&e, &["leg.R.foot"])[0].y < ik_pose[0].y - 0.2);
}

#[test]
fn switch_refusals() {
    let mut e = built();
    e.scene.select_item(None);
    assert!(err(&mut e, "operandi.acs.ikfk").contains("Select a controller"));
    assert!(err(&mut e, "operandi.acs.ikfk limb:neck").contains("limb is arm.L"));
    assert!(err(&mut e, "operandi.acs.ikfk limb:arm.L to:up").contains("to is ik"));
    let mut s = Editor::default();
    ok(&mut s, "operandi.acs.rigAdd preset:simpleBiped");
    ok(&mut s, "operandi.acs.build");
    assert!(err(&mut s, "operandi.acs.ikfk limb:arm.L").contains("has no IK"));
}
