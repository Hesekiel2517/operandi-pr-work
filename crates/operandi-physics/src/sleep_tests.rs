//! Bodies that start asleep: they hold still on what they rest on until
//! something hits them, at any size, and a resumed run agrees with a
//! straight one.

use std::sync::atomic::AtomicBool;

use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

/// Side of the small cube, m: the size of a grain of popcorn.
const SMALL: f32 = 0.004;
/// Side of the cube that gets hit, m.
const CUBE: f32 = 0.05;
/// How far a sleeping body may drift, m (none at all is expected).
const STILL: f32 = 1.0e-6;
/// How close a woken body comes back to rest where it should, m.
const REST: f32 = 0.002;
/// How far the hit may push a body into the floor for a moment, m: far
/// less than the cube, which the lost contact let fall right through.
const DENT: f32 = 0.006;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

/// A cube of side `side` whose bottom is at y = `bottom`.
fn cube(id: u64, side: f32, bottom: f32, asleep: bool) -> (BodyDesc, ColliderDesc) {
    let mut cube = body(id, BodyKind::Dynamic, [0.0, bottom + 0.5 * side, 0.0]);
    cube.start_asleep = asleep;
    let shape = ColliderShape::Box {
        half_extents: [0.5 * side; 3],
    };
    (cube, collider(BodyId(id), shape))
}

/// A static floor `thickness` thick whose top is at y = 0.
fn floor(thickness: f32) -> (BodyDesc, ColliderDesc) {
    let floor = body(GROUND_ID.0, BodyKind::Static, [0.0, -0.5 * thickness, 0.0]);
    let shape = ColliderShape::Box {
        half_extents: [0.2, 0.5 * thickness, 0.2],
    };
    (floor, collider(GROUND_ID, shape))
}

fn scene(parts: Vec<(BodyDesc, ColliderDesc)>, frame_end: i32) -> SimSetup {
    let mut setup = falling_cubes(0, frame_end);
    (setup.bodies, setup.colliders) = parts.into_iter().unzip();
    setup
}

fn y_of(sim: &Simulation, frame: i32, id: u64) -> (f32, bool) {
    let state = sim.frame(frame).unwrap().state;
    let body = state.body(BodyId(id)).unwrap();
    (body.pose.position[1], body.asleep)
}

both_solvers! {
    // Rapier 0.36 used to lose the floor contact of a body that went in
    // asleep: a frame of free fall (9 mm) took a 4 mm body right through
    // an 8 mm floor (rapier_sleep.rs).
    fn a_small_body_that_starts_asleep_stays_on_a_thin_floor() {
        let setup = scene(vec![floor(2.0 * SMALL), cube(100, SMALL, 0.0, true)], 24);
        let sim = run(setup, 24);
        for frame in 1..=24 {
            let (y, asleep) = y_of(&sim, frame, 100);
            assert!((y - 0.5 * SMALL).abs() < STILL, "frame {frame}: y {y}");
            assert!(asleep, "frame {frame}: woke with nothing touching it");
        }
    }

    fn a_body_that_starts_asleep_holds_still_until_hit_then_rests_again() {
        let low = cube(100, CUBE, 0.0, true);
        let high = cube(101, CUBE, 3.0 * CUBE, false);
        let sim = run(scene(vec![floor(CUBE), low, high], 48), 48);
        let (start, _) = y_of(&sim, 1, 100);
        let mut woke = false;
        for frame in 1..=48 {
            let (y, asleep) = y_of(&sim, frame, 100);
            woke |= !asleep;
            if !woke {
                assert!((y - start).abs() < STILL, "frame {frame}: moved asleep");
            }
            assert!(y > 0.5 * CUBE - DENT, "frame {frame}: sank to {y}");
        }
        assert!(woke, "the falling cube never woke it");
        let (y, _) = y_of(&sim, 48, 100);
        let (top, _) = y_of(&sim, 48, 101);
        assert!((y - 0.5 * CUBE).abs() < REST, "rests at {y}");
        assert!((top - 1.5 * CUBE).abs() < REST, "the other rests at {top}");
    }

    fn a_resumed_run_with_sleeping_bodies_matches_a_straight_one() {
        let setup = || {
            let low = cube(100, SMALL, 0.0, true);
            let high = cube(101, SMALL, 2.0 * SMALL, false);
            scene(vec![floor(2.0 * SMALL), low, high], 24)
        };
        let straight = run(setup(), 24);
        // The loaded run carries on from a restored world, not a fresh one.
        let name = format!("{}.opsim", straight.solver_name());
        let path = scratch("sleep").join(name);
        run(setup(), 17).save(&path, 1).unwrap();
        let mut resumed = Simulation::load(&path, 1, setup()).unwrap();
        resumed
            .advance_to(24, &AtomicBool::new(false), |_| {})
            .unwrap();
        for frame in 1..=24 {
            assert_eq!(
                straight.frame(frame).unwrap().state,
                resumed.frame(frame).unwrap().state,
                "frame {frame}"
            );
        }
    }
}
