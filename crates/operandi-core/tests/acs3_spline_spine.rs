//! ACS3 port phase 2 step 2 (`acs3_spline_spine.rs`): the ACS3 Biped's
//! spline spine. Lower and Upper controllers bend the vertebrae between
//! them; each vertebra and the chest keep a Tweak riding on the spline.
use glam::{DMat4, DQuat, DVec3};
use operandi_core::acs3_spline_spine;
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

fn posed(e: &Editor, id: u64) -> DMat4 {
    rig_commands::evaluated_world(&e.scene, id)
}

fn joint_at(e: &Editor, role: &str) -> DVec3 {
    posed(e, rig(e).joint(role).unwrap()).w_axis.truncate()
}

fn joint_turn(e: &Editor, role: &str) -> DQuat {
    posed(e, rig(e).joint(role).unwrap())
        .to_scale_rotation_translation()
        .1
}

fn near(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 1e-6, "{a} vs {b}");
}

fn built() -> Editor {
    let mut e = Editor::default();
    ok(&mut e, "operandi.acs.rigAdd height:2");
    ok(&mut e, "operandi.acs.build");
    ok(&mut e, "operandi.acs.context context:animate");
    e
}

/// The spine joints bottom to top: hips, vertebrae 1..=n, chest.
fn spine(r: &CharacterRig) -> Vec<String> {
    let mut out = vec!["spine.C.root".to_string()];
    out.extend((1..=r.options.spine).map(acs3_biped::vertebra_role));
    out.push("spine.C.chest".into());
    out
}

#[test]
fn build_makes_lower_upper_and_tweaks_and_nothing_moves_at_rest() {
    let e = built();
    let r = rig(&e);
    let c = |role: &str| r.controller(role).unwrap_or_else(|| panic!("{role}"));
    let parent = |id: u64| e.scene.item(id).unwrap().parent;
    let name = |id: u64| e.scene.item(id).unwrap().name.clone();
    let world = |id: u64| e.scene.world_matrix(id).unwrap();
    // ACS3's names and hierarchy: Lower and Upper under the Root, the
    // Hips under Lower; the Tweaks under the spine's outputs.
    assert_eq!(name(c("spine.C.lower")), "Spine_Lower (Ctrl)");
    assert_eq!(name(c("spine.C.upper")), "Spine_Upper (Ctrl)");
    assert_eq!(name(c("spine.C.chest")), "Spine_Chest_Tweak (Ctrl)");
    assert_eq!(name(c("spine.C.vertebra2")), "Spine_Vertebra2_Tweak (Ctrl)");
    assert_eq!(parent(c("spine.C.lower")), Some(c("root.C.main")));
    assert_eq!(parent(c("spine.C.upper")), Some(c("root.C.main")));
    assert_eq!(parent(c("spine.C.root")), Some(c("spine.C.lower")));
    for t in ["spine.C.vertebra1", "spine.C.vertebra3", "spine.C.chest"] {
        let p = parent(c(t)).unwrap();
        assert!(
            r.spine_rig.iter().any(|s| s.item == p),
            "{t} rides the spline"
        );
    }
    // The neck and shoulders hang from the chest Tweak.
    assert_eq!(parent(c("neck.C.seg1")), Some(c("spine.C.chest")));
    assert_eq!(parent(c("shoulder.L.base")), Some(c("spine.C.chest")));
    // Lower sits at Vertebra 1 turned like the hips bone; Upper at the
    // chest, turned like it.
    let j = |role: &str| world(r.joint(role).unwrap());
    near(
        world(c("spine.C.lower")).w_axis.truncate(),
        j("spine.C.vertebra1").w_axis.truncate(),
    );
    near(
        world(c("spine.C.lower")).z_axis.truncate().normalize(),
        j("spine.C.root").z_axis.truncate().normalize(),
    );
    near(
        world(c("spine.C.upper")).w_axis.truncate(),
        j("spine.C.chest").w_axis.truncate(),
    );
    // At rest the spline leaves every joint and Tweak where Build put it.
    for p in r.joints.iter().chain(&r.controllers) {
        let (a, b) = (posed(&e, p.item), world(p.item));
        assert!(a.abs_diff_eq(b, 1e-9), "{} moved at rest", p.role);
    }
    // The spine's own items never show, in any context.
    let mut e = e;
    for ctx in ["guide", "form", "animate"] {
        ok(&mut e, &format!("operandi.acs.context context:{ctx}"));
        for p in &r.spine_rig {
            assert!(
                character_rig::hidden_by_context(&e.scene, p.item),
                "{}",
                p.role
            );
        }
    }
}

#[test]
fn weights_fall_off_smoothly_from_each_end() {
    let (lo, hi) = (DVec3::ZERO, DVec3::Y);
    let w = |y: f64| acs3_spline_spine::weights(lo, hi, DVec3::new(0.3, y, 0.));
    assert_eq!(w(0.), (1., 0.));
    assert_eq!(w(1.), (0., 1.));
    assert_eq!(w(-0.5), (1., 0.), "below Vertebra 1 stays with Lower");
    let (a, b) = w(0.5);
    assert!((a - 0.5).abs() < 1e-12 && (b - 0.5).abs() < 1e-12);
    // Smooth: a quarter of the way up Upper has much less than a quarter.
    let (a, b) = w(0.25);
    assert!((a + b - 1.).abs() < 1e-12);
    assert!((b - 0.15625).abs() < 1e-12, "{b}");
}

#[test]
fn moving_upper_bends_the_spine_and_keeps_its_lengths() {
    let mut e = built();
    let r = rig(&e);
    let roles = spine(&r);
    let before: Vec<DVec3> = roles.iter().map(|j| joint_at(&e, j)).collect();
    let steps = e.history.undo.len();
    ok(
        &mut e,
        "operandi.acs.controllerMove controller:spine.C.upper offset:0.3,0,0",
    );
    assert_eq!(e.history.undo.len(), steps + 1, "one undo step");
    let after: Vec<DVec3> = roles.iter().map(|j| joint_at(&e, j)).collect();
    // The hips and Vertebra 1 stay; each joint higher up leans further
    // towards the move.
    near(after[0], before[0]);
    near(after[1], before[1]);
    let lean: Vec<f64> = after.iter().zip(&before).map(|(a, b)| a.x - b.x).collect();
    for k in 2..lean.len() {
        assert!(lean[k] > lean[k - 1] + 1e-4, "lean {lean:?}");
    }
    assert!(
        lean[lean.len() - 1] > 0.1,
        "the chest goes with Upper: {lean:?}"
    );
    // Stretch is off: every vertebra keeps its length.
    for k in 1..roles.len() {
        let (l0, l1) = (
            before[k].distance(before[k - 1]),
            after[k].distance(after[k - 1]),
        );
        assert!((l0 - l1).abs() < 1e-9, "{} {l0} -> {l1}", roles[k]);
    }
    // The neck rides on the chest.
    let neck = joint_at(&e, "neck.C.seg1");
    assert!(neck.x > 0.1, "{neck}");
    e.dispatch(Command::Undo).unwrap();
    for (j, b) in roles.iter().zip(&before) {
        near(joint_at(&e, j), *b);
    }
}

#[test]
fn turning_upper_spreads_the_twist_up_the_spine() {
    let mut e = built();
    let r = rig(&e);
    let roles = spine(&r);
    let rest: Vec<DQuat> = roles.iter().map(|j| joint_turn(&e, j)).collect();
    ok(
        &mut e,
        "operandi.acs.controllerTurn controller:spine.C.upper axis:0,1,0 angle:0.8",
    );
    let twist: Vec<f64> = roles
        .iter()
        .zip(&rest)
        .map(|(j, q0)| (joint_turn(&e, j) * q0.inverse()).angle_between(DQuat::IDENTITY))
        .collect();
    // The chest turns all the way with Upper; the vertebrae below turn
    // less the lower they are; the hips not at all.
    assert!((twist[twist.len() - 1] - 0.8).abs() < 1e-6, "{twist:?}");
    assert!(twist[0] < 1e-9, "{twist:?}");
    for k in 2..twist.len() {
        assert!(twist[k] > twist[k - 1], "{twist:?}");
    }
    assert!(twist[twist.len() - 2] < 0.8, "{twist:?}");
}

#[test]
fn turning_lower_swings_the_hips_and_legs_and_the_chest_keeps_its_turn() {
    let mut e = built();
    let hips = joint_at(&e, "spine.C.root");
    let knee = joint_at(&e, "leg.L.shin");
    let chest = joint_turn(&e, "spine.C.chest");
    ok(
        &mut e,
        "operandi.acs.controllerTurn controller:spine.C.lower axis:1,0,0 angle:0.4",
    );
    assert!(joint_at(&e, "spine.C.root").distance(hips) > 1e-3);
    assert!(joint_at(&e, "leg.L.shin").distance(knee) > 1e-2);
    // Upper didn't move, so the chest keeps its turn (ACS3's chest output
    // turns with Upper).
    let q = joint_turn(&e, "spine.C.chest");
    assert!(q.angle_between(chest) < 1e-6);
}

#[test]
fn a_tweak_turns_its_vertebra_and_carries_the_ones_above() {
    let mut e = built();
    let v1 = joint_at(&e, "spine.C.vertebra1");
    let v2 = joint_at(&e, "spine.C.vertebra2");
    let v3 = joint_at(&e, "spine.C.vertebra3");
    let q2 = joint_turn(&e, "spine.C.vertebra2");
    ok(
        &mut e,
        "operandi.acs.controllerTurn controller:spine.C.vertebra2 axis:0,0,1 angle:0.5",
    );
    near(joint_at(&e, "spine.C.vertebra1"), v1);
    near(joint_at(&e, "spine.C.vertebra2"), v2);
    assert!(joint_turn(&e, "spine.C.vertebra2").angle_between(q2) > 0.1);
    assert!(joint_at(&e, "spine.C.vertebra3").distance(v3) > 1e-3);
    // The Tweak is drawn where it rides, with its joint.
    let r = rig(&e);
    let tweak = r.controller("spine.C.vertebra2").unwrap();
    let posed_rig = rig_eval::evaluate(&e.scene);
    let lines = acs3_controllers::posed_shape_lines(&e.scene, tweak, &posed_rig);
    let centre = lines.iter().map(|l| l[0]).sum::<DVec3>() / lines.len() as f64;
    near(centre, joint_at(&e, "spine.C.vertebra2"));
    // Moving a Tweak moves its vertebra off the spline.
    ok(
        &mut e,
        "operandi.acs.controllerMove controller:spine.C.vertebra2 offset:0,0,0.05",
    );
    assert!((joint_at(&e, "spine.C.vertebra2").z - v2.z - 0.05).abs() < 1e-6);
}

#[test]
fn rebuild_follows_guides_and_counts_and_keeps_ids() {
    let mut e = built();
    let r = rig(&e);
    let (lower, upper) = (
        r.controller("spine.C.lower").unwrap(),
        r.controller("spine.C.upper").unwrap(),
    );
    let helpers = r.spine_rig.len();
    ok(&mut e, "operandi.acs.context context:guide");
    ok(
        &mut e,
        "operandi.acs.guideMove guide:spine.C.chest position:0,1.38,0.02",
    );
    ok(&mut e, "operandi.acs.build");
    let r2 = rig(&e);
    assert_eq!(r2.controller("spine.C.lower"), Some(lower));
    assert_eq!(r2.controller("spine.C.upper"), Some(upper));
    assert_eq!(r2.spine_rig.len(), helpers);
    near(
        e.scene.world_matrix(upper).unwrap().w_axis.truncate(),
        DVec3::new(0., 1.38, 0.02),
    );
    for p in r2.joints.iter().chain(&r2.controllers) {
        let (a, b) = (posed(&e, p.item), e.scene.world_matrix(p.item).unwrap());
        assert!(
            a.abs_diff_eq(b, 1e-9),
            "{} moved at rest after a rebuild",
            p.role
        );
    }
    // Fewer and more vertebrae: helpers follow, the rest still holds and
    // the spine still bends.
    for n in [2u32, 5] {
        let old: Vec<u64> = rig(&e).spine_rig.iter().map(|p| p.item).collect();
        ok(&mut e, &format!("operandi.acs.options spine:{n}"));
        let r = rig(&e);
        assert!(r.controller(&acs3_biped::vertebra_role(n)).is_some());
        assert!(r.controller(&acs3_biped::vertebra_role(n + 1)).is_none());
        for p in &r.spine_rig {
            assert!(e.scene.item(p.item).is_some());
        }
        assert!(
            e.scene
                .animation
                .rig
                .pieces
                .iter()
                .all(|p| !old.contains(&p.item) || e.scene.item(p.item).is_some()),
            "no pieces left on deleted helpers"
        );
        for p in r.joints.iter().chain(&r.controllers) {
            let (a, b) = (posed(&e, p.item), e.scene.world_matrix(p.item).unwrap());
            assert!(
                a.abs_diff_eq(b, 1e-9),
                "{} moved at rest, spine {n}",
                p.role
            );
        }
        let chest = joint_at(&e, "spine.C.chest");
        ok(
            &mut e,
            "operandi.acs.controllerMove controller:spine.C.upper offset:0.2,0,0",
        );
        assert!(
            joint_at(&e, "spine.C.chest").x > chest.x + 0.05,
            "spine {n}"
        );
        e.dispatch(Command::Undo).unwrap();
    }
    let r = rig(&e);
    assert_eq!(r.options.spine, 5);
    // Two pins per deformed point: 5 outputs and up points, the chest
    // output, 4 deformed vertebrae and 4 deformed up points with two pins
    // each, and the group.
    assert_eq!(r.spine_rig.len(), 5 + 5 + 1 + 4 * 3 + 4 * 2 + 1);
}

#[test]
fn spline_spine_saves_as_native_80_and_reopens_posed_the_same() {
    let mut e = built();
    ok(
        &mut e,
        "operandi.acs.controllerMove controller:spine.C.upper offset:0.2,0,0.1",
    );
    ok(
        &mut e,
        "operandi.acs.controllerTurn controller:spine.C.upper axis:0,1,0 angle:0.5",
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 80);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.character_rigs(), e.scene.character_rigs());
    let r = rig(&e);
    for p in &r.joints {
        let (a, b) = (
            posed(&e, p.item),
            rig_commands::evaluated_world(&back, p.item),
        );
        assert!(a.abs_diff_eq(b, 1e-9), "{} differs after reopening", p.role);
    }
    let mut old = doc.clone();
    old["version"] = 79.into();
    let msg = persistence::decode(&serde_json::to_vec(&old).unwrap()).unwrap_err();
    assert!(msg.contains("version 80"), "{msg}");
}

#[test]
fn controller_move_refusals() {
    let mut e = built();
    let msg = err(
        &mut e,
        "operandi.acs.controllerMove controller:spine.C.upper",
    );
    assert!(msg.contains("offset"), "{msg}");
    assert!(
        err(
            &mut e,
            "operandi.acs.controllerMove controller:spine.C.chestTip offset:0,1,0"
        )
        .contains("No controller for")
    );
    let helper = rig(&e).spine_rig[1].item;
    assert!(
        err(
            &mut e,
            &format!("operandi.acs.controllerMove controller:{helper} offset:0,1,0")
        )
        .contains("isn't one of the rig's controllers")
    );
    // A zero move is no undo step.
    let steps = e.history.undo.len();
    ok(
        &mut e,
        "operandi.acs.controllerMove controller:spine.C.upper offset:0,0,0",
    );
    assert_eq!(e.history.undo.len(), steps);
    assert_eq!(rig(&e).context, RigContext::Animate);
}
