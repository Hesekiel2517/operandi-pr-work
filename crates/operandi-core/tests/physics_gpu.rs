//! The solver's Compute setting, core side (physics stage 7): set by
//! command, undone, saved and reopened, sent to the solver, and particles
//! computed on the graphics card land where the CPU's do (within a small
//! tolerance). Without a card that computes, the setting runs on the CPU
//! and the comparison is exact.
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::physics_items::SolverCompute;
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

fn compute(e: &Editor) -> SolverCompute {
    e.scene
        .dynamics_solvers()
        .next()
        .unwrap()
        .dynamics_solver()
        .unwrap()
        .compute
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

/// A floor collider and a particle fountain over it; the Particles item.
fn fountain() -> (Editor, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let floor = e.scene.active_mut().unwrap();
    floor.mesh = cube_geometry(DVec3::ZERO, dvec3(20., 1., 20.))
        .unwrap()
        .into();
    floor.transform.translation = dvec3(0., -0.5, 0.);
    let floor = floor.id;
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{floor}"),
    );
    e.scene.select_item(None);
    ok(&mut e, "operandi.physics.particles.add position:[0,1,0]");
    let system = e.scene.particle_systems().next().unwrap().id;
    (e, system)
}

fn points(e: &Editor, id: u64) -> Vec<DVec3> {
    e.evaluated(Purpose::Final)
        .item(id)
        .unwrap()
        .mesh
        .vertices
        .clone()
}

#[test]
fn compute_is_a_solver_setting_that_undoes_and_saves() {
    let (mut e, _) = fountain();
    assert_eq!(compute(&e), SolverCompute::Cpu);
    let plain = persistence::encode(&e.scene).unwrap();
    assert!(!String::from_utf8_lossy(&plain).contains("compute"));
    ok(&mut e, "operandi.physics.solver.set attr:compute value:gpu");
    assert_eq!(compute(&e), SolverCompute::Gpu);
    let query: Value = serde_json::from_str(
        &command_line::run_line(&mut e, "operandi.physics.query")
            .unwrap()
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(query["solvers"][0]["compute"], "gpu");
    let bytes = persistence::encode(&e.scene).unwrap();
    // A v101 build would drop the setting: it needs 102 (review of #862).
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 102);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.dynamics_solvers()
            .next()
            .unwrap()
            .dynamics_solver()
            .unwrap()
            .compute,
        SolverCompute::Gpu
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(compute(&e), SolverCompute::Cpu);
    assert!(!err(&mut e, "operandi.physics.solver.set attr:compute value:tpu").is_empty());
}

#[test]
fn particles_on_the_graphics_card_land_where_the_cpus_do() {
    let (mut e, system) = fountain();
    ok(&mut e, "operandi.physics.simulate frame:30");
    go_to(&mut e, 30);
    let cpu = points(&e, system);
    assert!(!cpu.is_empty());
    ok(&mut e, "operandi.physics.solver.set attr:compute value:gpu");
    ok(&mut e, "operandi.physics.simulate frame:30");
    go_to(&mut e, 30);
    let gpu = points(&e, system);
    assert_eq!(gpu.len(), cpu.len(), "the same particles");
    for (c, g) in cpu.iter().zip(&gpu) {
        assert!(c.distance(*g) < 1.0e-2, "{c} on the CPU, {g} on the card");
    }
    assert!(
        gpu.iter().all(|p| p.y > -1.0e-3),
        "none fell through the floor"
    );
}
