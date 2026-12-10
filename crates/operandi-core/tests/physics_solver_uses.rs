//! Which kinds of simulation a Dynamics Solver drives
//! (physics_solver_uses.rs), which the solver's tab uses to grey the
//! settings that reach nothing.
use glam::DVec3;
use operandi_core::physics_items::SolverUses;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn cube(e: &mut Editor) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.4))
        .unwrap()
        .into();
    item.id
}

fn uses(e: &Editor) -> SolverUses {
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    e.scene.solver_uses(solver)
}

#[test]
fn a_solver_knows_what_it_simulates() {
    let mut e = Editor::default();
    let ground = cube(&mut e);
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{ground}"),
    );
    assert_eq!(
        uses(&e),
        SolverUses::default(),
        "a collider alone is no rigid sim"
    );

    let body = cube(&mut e);
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{body}"));
    assert!(uses(&e).rigid && uses(&e).steps_shared());
    assert!(!uses(&e).has_own_steps());

    let sand = cube(&mut e);
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{sand} type:sand"),
    );
    let water = cube(&mut e);
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{water} type:liquid"),
    );
    let u = uses(&e);
    assert!(u.mpm && u.flip && u.has_own_steps());
    assert!(!u.particles && !u.cloth && !u.smoke);
    assert!(!u.computes());

    // Compute reaches smoke too: the graphics card moves it (#976).
    ok(&mut e, "operandi.physics.smoke.add");
    assert!(uses(&e).smoke && uses(&e).computes());
}

#[test]
fn members_of_another_solver_dont_count() {
    let mut e = Editor::default();
    let body = cube(&mut e);
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{body}"));
    let first = e.scene.dynamics_solvers().next().unwrap().id;
    let second = e.scene.add_dynamics_solver().unwrap();
    assert!(e.scene.solver_uses(first).rigid);
    assert_eq!(e.scene.solver_uses(second), SolverUses::default());
}
