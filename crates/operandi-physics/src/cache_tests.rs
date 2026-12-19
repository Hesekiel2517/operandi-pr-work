//! The cache's memory budget (cache.rs): frames past it keep their
//! points in the spill file and read back the same, stepping resumes
//! from them, and a frame simulated again gives its place back.

use std::sync::atomic::AtomicBool;

use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

const SYSTEM: u64 = 100;
const FRAMES: i32 = 30;
/// Under one frame of this scene, so every frame but the last read
/// leaves memory.
const TIGHT: u64 = 1;

/// A ground and a burst of 2000 particles falling on it: each frame's
/// points are well past the size that stays in memory regardless.
fn burst() -> SimSetup {
    let (ground_body, ground_collider) = ground();
    let mut emitter = EmitterDesc::new(EmitterId(200), Pose::at([0.0, 2.0, 0.0]), 2, FRAMES);
    emitter.rate = 0.0;
    emitter.burst = 2000;
    emitter.lifetime = 0.0;
    emitter.spread = 1.0;
    let mut system = ParticleSystemDesc::new(ParticleSystemId(SYSTEM));
    system.emitters.push(emitter);
    SimSetup {
        settings: settings(FRAMES),
        bodies: vec![ground_body],
        colliders: vec![ground_collider],
        kinematic_tracks: Vec::new(),
        constraints: Vec::new(),
        flips: Vec::new(),
        forces: Vec::new(),
        goals: Vec::new(),
        hook_key: None,
        particles: vec![system],
        cloths: Vec::new(),
        mpms: Vec::new(),
        smokes: Vec::new(),
    }
}

fn run(budget: u64, to: i32) -> Simulation {
    let mut sim = Simulation::new(burst()).unwrap();
    sim.set_cache_budget(budget);
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

/// Every frame's whole state.
fn states(sim: &Simulation) -> Vec<FrameState> {
    (1..=FRAMES)
        .map(|f| sim.frame(f).expect("simulated").state.clone())
        .collect()
}

#[test]
fn frames_past_the_budget_leave_memory_and_read_back_the_same() {
    let roomy = run(DEFAULT_CACHE_BUDGET, FRAMES);
    assert_eq!(roomy.cache_memory().on_disk, 0, "no spill file needed");
    let one_frame = roomy.cache_memory().in_memory / (FRAMES as u64 - 1);
    assert!(one_frame > 100_000, "2000 particles: {one_frame} bytes");

    let mut tight = run(TIGHT, FRAMES);
    let memory = tight.cache_memory();
    assert!(memory.in_memory <= 3 * one_frame, "{memory:?}");
    assert!(memory.on_disk > 20 * one_frame / 2, "{memory:?}");
    assert_eq!(tight.cache_problem(), None);
    // Reading brings frames in; trimming takes them out again.
    assert_eq!(states(&tight), states(&roomy));
    assert!(tight.cache_memory().in_memory > 20 * one_frame);
    tight.trim_cache();
    assert!(tight.cache_memory().in_memory <= 3 * one_frame);
    assert_eq!(states(&tight), states(&roomy), "and they read back again");
}

#[test]
fn bodies_and_status_are_read_without_the_points() {
    let tight = run(TIGHT, FRAMES);
    let before = tight.cache_memory().in_memory;
    for frame in 1..=FRAMES {
        let view = tight.frame_bodies(frame).expect("simulated");
        assert_eq!(view.state.frame, frame);
        assert_eq!(view.state.bodies.len(), 1, "the ground");
        assert_eq!(tight.frame_status(frame), FrameStatus::Valid);
    }
    assert_eq!(tight.frame_status(FRAMES + 1), FrameStatus::Missing);
    assert_eq!(tight.cache_memory().in_memory, before);
    assert_eq!(tight.body_track(GROUND_ID).0.len(), FRAMES as usize);
    assert_eq!(tight.cache_memory().in_memory, before);
}

/// A longer range leaves frames 1 to 15 valid; stepping goes on from the
/// checkpoint at frame 11, whose particles come back from the spill file.
#[test]
fn stepping_resumes_from_a_frame_in_the_spill_file() {
    let longer = |sim: &mut Simulation| {
        let mut setup = sim.setup().clone();
        setup.settings.frame_end = FRAMES + 2;
        sim.update_setup(setup, 16).unwrap();
        sim.advance_to(FRAMES, &AtomicBool::new(false), |_| {})
            .unwrap();
    };
    let mut roomy = run(DEFAULT_CACHE_BUDGET, FRAMES);
    let mut tight = run(TIGHT, FRAMES);
    let straight = states(&roomy);
    longer(&mut roomy);
    longer(&mut tight);
    assert_eq!(tight.frame_status(FRAMES), FrameStatus::Valid);
    assert_eq!(states(&tight), states(&roomy));
    assert_eq!(
        states(&tight),
        straight,
        "the same frames as without a stop"
    );
}

#[test]
fn a_frame_simulated_again_gives_its_place_back() {
    let mut tight = run(TIGHT, FRAMES);
    let first = tight.cache_memory().on_disk;
    for gravity in [-5.0, -3.0, -1.0] {
        let mut setup = tight.setup().clone();
        setup.settings.gravity = [0.0, gravity, 0.0];
        tight.update_setup(setup, 1).unwrap();
        tight
            .advance_to(FRAMES, &AtomicBool::new(false), |_| {})
            .unwrap();
    }
    let after = tight.cache_memory().on_disk;
    assert!(after <= first + first / 10, "{first} bytes, then {after}");
}

#[test]
fn a_cache_file_holds_the_frames_from_the_spill_file_too() {
    let tight = run(TIGHT, FRAMES);
    let folder = scratch("cache-budget");
    let path = folder.join("scene.opsim");
    tight.save(&path, 5).unwrap();
    let back = Simulation::load(&path, 5, burst()).unwrap();
    assert_eq!(states(&back), states(&tight));
    let _ = std::fs::remove_dir_all(folder);
}

/// A copy of a cache reads the same pieces of the same file.
#[test]
fn a_copied_cache_shares_the_spill_file() {
    let tight = run(TIGHT, FRAMES);
    let copy = tight.cache.clone();
    let from_copy = copy.frames[&20].solved().state.clone();
    drop(copy);
    assert_eq!(tight.frame(20).unwrap().state, &from_copy);
}
