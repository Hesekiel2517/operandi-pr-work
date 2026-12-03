//! ACS3 port leftovers batch 2b (`acs3_base.rs`): the Base controller
//! that carries the whole rig and is the rig space.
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

#[test]
fn the_base_carries_the_root_and_starts_dynamic() {
    let mut e = built();
    let base = ctrl(&e, "base.C.main");
    assert_eq!(e.scene.item(base).unwrap().name, "Base_Main (Ctrl)");
    assert_eq!(
        e.scene.item(ctrl(&e, "root.C.main")).unwrap().parent,
        Some(base)
    );
    near(at(&e, base), DVec3::ZERO, 1e-9);
    let out = command_line::run_line(&mut e, "operandi.acs.query")
        .expect("headless")
        .unwrap()
        .expect("a query answers");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    let spaces = v["rigs"][0]["spaces"].as_array().unwrap();
    for role in ["base.C.main", "head.C.target"] {
        let s = spaces
            .iter()
            .find(|s| s["role"] == role)
            .unwrap_or_else(|| panic!("{role} isn't Dynamic"));
        assert_eq!(s["spaceName"], "Default", "{role}");
    }
}

#[test]
fn moving_the_base_moves_the_whole_rig() {
    let mut e = built();
    let r = rig(&e);
    let before: Vec<DVec3> = r.joints.iter().map(|j| at(&e, j.item)).collect();
    ok(
        &mut e,
        "operandi.acs.controllerMove controller:base.C.main offset:0.5,0,0.2",
    );
    for (j, b) in r.joints.iter().zip(&before) {
        near(at(&e, j.item), *b + DVec3::new(0.5, 0., 0.2), 1e-9);
    }
    // The head's target follows the Base (ACS3's rig space).
    let t = ctrl(&e, "head.C.target");
    let t0 = at(&e, t);
    ok(
        &mut e,
        "operandi.acs.controllerMove controller:root.C.main offset:0,0,0.3",
    );
    near(at(&e, t), t0, 1e-9);
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    for (j, b) in r.joints.iter().zip(&before) {
        near(at(&e, j.item), *b, 1e-9);
    }
}

#[test]
fn isolate_orientation_keeps_the_bases_turn() {
    let mut e = built();
    let arm = ctrl(&e, "arm.L.arm");
    ok(
        &mut e,
        "operandi.acs.controllerTurn controller:base.C.main axis:0,1,0 angle:0.6",
    );
    let with_base = rot(posed(&e, arm));
    ok(
        &mut e,
        "operandi.acs.controllerTurn controller:spine.C.upper axis:0,1,0 angle:0.4",
    );
    assert!(rot(posed(&e, arm)).angle_between(with_base) > 0.3);
    ok(
        &mut e,
        "operandi.acs.panelSet panel:arm.L channel:IsolateOrientation value:1",
    );
    // Back to the Base's turn, not the rig item's.
    assert!(rot(posed(&e, arm)).angle_between(with_base) < 1e-6);
}

#[test]
fn rebuild_and_save_keep_the_base() {
    let mut e = built();
    let base = ctrl(&e, "base.C.main");
    let n = e.scene.animation.rig.pieces.len();
    ok(&mut e, "operandi.acs.context context:guide");
    ok(&mut e, "operandi.acs.build");
    ok(&mut e, "operandi.acs.context context:animate");
    assert_eq!(ctrl(&e, "base.C.main"), base);
    assert_eq!(e.scene.animation.rig.pieces.len(), n);
    let r = rig(&e);
    for p in r.joints.iter().chain(&r.controllers) {
        let (a, b) = (posed(&e, p.item), e.scene.world_matrix(p.item).unwrap());
        assert!(a.abs_diff_eq(b, 1e-6), "{} moved at rest", p.role);
    }
    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back.animation.rig.pieces, e.scene.animation.rig.pieces);
}

#[test]
fn the_space_field_lists_the_selected_controllers_spaces() {
    use operandi_core::character_rig_commands::selected_spaces;
    let mut e = built();
    let hand = ctrl(&e, "arm.L.ikHand");
    // A Fixed controller (the Root) offers nothing.
    e.scene.select_item(Some(ctrl(&e, "root.C.main")));
    assert!(selected_spaces(&e.scene).is_none());
    ok(
        &mut e,
        "operandi.acs.spaceAdd controller:arm.L.ikHand parent:head.C.base",
    );
    e.scene.select_item(Some(hand));
    let c = selected_spaces(&e.scene).expect("a Dynamic controller");
    assert_eq!(c.controller, hand);
    assert_eq!(c.spaces.len(), 3);
    assert_eq!(&c.spaces[..2], ["World", "Default"]);
    assert_eq!(c.current, 2);
    // What a pick in the field runs: switch to World.
    let at0 = at(&e, hand);
    ok(
        &mut e,
        &format!("operandi.acs.spaceSet controller:{hand} space:0"),
    );
    assert_eq!(selected_spaces(&e.scene).unwrap().current, 0);
    near(at(&e, hand), at0, 1e-9);
}
