//! Activation (physics stage 8c): a body set to Start Asleep stays where
//! it is, even in the air, until something hits it; then it moves like
//! any body. On both solvers. Saves as version 106. Provisional
//! (PHYS-Q18c).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn add_box(e: &mut Editor, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

/// A sleeping box at 2 m and, when `hammer`, a box dropped onto it from
/// 4 m; the sleeping box's height at frame 40.
fn height_after(method: &str, hammer: bool) -> f64 {
    let mut e = Editor::default();
    let floor = add_box(&mut e, dvec3(0., -0.25, 0.), dvec3(10., 0.5, 10.));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{floor}"),
    );
    let sleeper = add_box(&mut e, dvec3(0., 2., 0.), DVec3::splat(0.5));
    ok(
        &mut e,
        &format!("operandi.physics.makeDynamic item:{sleeper}"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.set item:{sleeper} attr:asleep value:on"),
    );
    if hammer {
        let h = add_box(&mut e, dvec3(0.05, 4., 0.), DVec3::splat(0.5));
        ok(&mut e, &format!("operandi.physics.makeDynamic item:{h}"));
    }
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    ok(
        &mut e,
        &format!("operandi.physics.solver.set item:{solver} attr:method value:{method}"),
    );
    ok(&mut e, "operandi.physics.simulate frame:40");
    let t = e.scene.time.rate.tick_of(40);
    e.set_current_time(t, false).unwrap();
    let shown = e.evaluated(Purpose::Final);
    shown.world_matrix(sleeper).unwrap().w_axis.y
}

#[test]
fn a_sleeping_body_waits_in_the_air_until_hit() {
    for method in ["rapier", "avbd"] {
        let alone = height_after(method, false);
        assert!(
            (alone - 2.0).abs() < 1e-3,
            "{method}: it stays put: {alone}"
        );
        let hit = height_after(method, true);
        assert!(hit < 1.5, "{method}: the hit wakes it and it falls: {hit}");
    }
}

#[test]
fn start_asleep_saves_as_version_106_and_undoes() {
    let mut e = Editor::default();
    let b = add_box(&mut e, DVec3::ZERO, DVec3::ONE);
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{b}"));
    ok(
        &mut e,
        &format!("operandi.physics.set item:{b} attr:asleep value:on"),
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 106);
    let back = persistence::decode(&bytes).unwrap();
    assert!(back.item(b).unwrap().physics_body().unwrap().start_asleep);
    e.dispatch(Command::Undo).unwrap();
    assert!(
        !e.scene
            .item(b)
            .unwrap()
            .physics_body()
            .unwrap()
            .start_asleep
    );
}
