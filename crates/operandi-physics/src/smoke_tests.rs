//! Smoke and fire (stage 9): rising and sinking smoke, fading, an
//! incompressible velocity, flow around a body, burning fuel, wind, bad
//! domains, determinism, resume and the cache file. Grids stay small (20³
//! or so) because tests run unoptimised.

use std::sync::atomic::AtomicBool;

use crate::opsim_tests::scratch;
use crate::results::BodyState;
use crate::shape_cache::ShapeCache;
use crate::smoke_advect::Dims;
use crate::smoke_pressure::outflow;
use crate::smoke_world::{SmokeGrid, SmokeWorld};
use crate::test_scenes::*;
use crate::*;

const SMOKE: u64 = 900;
const BLOCK: u64 = 2;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn smoke(sim: &Simulation, frame: i32) -> SmokeFrame {
    sim.frame(frame).unwrap().state.smokes[0].clone()
}

/// A 1 m box of air standing on y = 0, 20 voxels a side, with one source.
fn domain(source: SmokeSource) -> SmokeDesc {
    let mut desc = SmokeDesc::new(SmokeId(SMOKE), [-0.5, 0.0, -0.5], [0.5, 1.0, 0.5], 0.05);
    desc.sources.push(source);
    desc
}

/// A hot sphere of smoke near the floor.
fn hot_source() -> SmokeSource {
    SmokeSource::new(
        SmokeShape::Sphere { radius: 0.12 },
        Pose::at([0.0, 0.2, 0.0]),
    )
}

fn scene(desc: SmokeDesc, frames: i32) -> SimSetup {
    SimSetup {
        settings: settings(frames),
        bodies: Vec::new(),
        colliders: Vec::new(),
        kinematic_tracks: Vec::new(),
        constraints: Vec::new(),
        flips: Vec::new(),
        forces: Vec::new(),
        goals: Vec::new(),
        hook_key: None,
        particles: Vec::new(),
        cloths: Vec::new(),
        mpms: Vec::new(),
        smokes: vec![desc],
    }
}

/// The scene with a static 0.3 m box at `centre`.
fn with_block(mut setup: SimSetup, centre: Vec3) -> SimSetup {
    setup.bodies.push(body(BLOCK, BodyKind::Static, centre));
    setup.colliders.push(collider(
        BodyId(BLOCK),
        ColliderShape::Box {
            half_extents: [0.15; 3],
        },
    ));
    setup
}

/// The density-weighted mean position.
fn centroid(f: &SmokeFrame) -> Vec3 {
    let mut sum = [0.0f64; 3];
    let mut total = 0.0f64;
    for (voxel, d) in f.voxels(SmokeChannel::Density) {
        let p = f.voxel_centre(voxel);
        for a in 0..3 {
            sum[a] += f64::from(p[a]) * f64::from(d);
        }
        total += f64::from(d);
    }
    assert!(total > 0.0, "no smoke");
    sum.map(|s| (s / total) as f32)
}

#[test]
fn hot_smoke_rises() {
    let sim = run(scene(domain(hot_source()), 12), 12);
    let early = centroid(&smoke(&sim, 3))[1];
    let late = centroid(&smoke(&sim, 12))[1];
    assert!(late > early + 0.1, "{early} -> {late}");
    // It rises straight: nothing pushes it sideways.
    let c = centroid(&smoke(&sim, 12));
    assert!(c[0].abs() < 0.02 && c[2].abs() < 0.02, "{c:?}");
}

#[test]
fn dense_cold_smoke_sinks_and_still_smoke_stays() {
    let mut source = hot_source();
    source.frame = Pose::at([0.0, 0.7, 0.0]);
    source.temperature = 0.0;
    source.density = 5.0;
    source.end = 3;
    let mut desc = domain(source);
    desc.density_weight = 5.0;
    let sim = run(scene(desc.clone(), 12), 12);
    let early = centroid(&smoke(&sim, 3))[1];
    let late = centroid(&smoke(&sim, 12))[1];
    assert!(late < early - 0.05, "{early} -> {late}");
    // Without weight or heat nothing moves the air at all.
    desc.density_weight = 0.0;
    let sim = run(scene(desc, 12), 12);
    assert_eq!(centroid(&smoke(&sim, 3)), centroid(&smoke(&sim, 12)));
}

#[test]
fn dissipation_reduces_density() {
    let mut source = hot_source();
    source.temperature = 0.0;
    source.end = 2;
    let mut desc = domain(source);
    desc.density_weight = 0.0;
    let kept = run(scene(desc.clone(), 10), 10);
    let before = smoke(&kept, 2).total(SmokeChannel::Density);
    let after = smoke(&kept, 10).total(SmokeChannel::Density);
    assert!(before > 0.0 && ((after - before) / before).abs() < 1e-5);
    desc.density_dissipation = 1.0;
    let faded = run(scene(desc, 10), 10);
    let before = smoke(&faded, 2).total(SmokeChannel::Density);
    let after = smoke(&faded, 10).total(SmokeChannel::Density);
    // 8 frames at 1/s with one step each: (1 / (1 + 1/24))^8.
    let expected = before * (1.0f64 / (1.0 + 1.0 / 24.0)).powi(8);
    assert!(
        ((after - expected) / expected).abs() < 1e-3,
        "{after} vs {expected}"
    );
}

/// Steps a world directly, so the test sees its face velocities.
fn step_world(setup: &SimSetup, frames: i32) -> (SmokeWorld, Vec<SmokeGrid>) {
    let setup = setup.clone().normalized();
    let world = SmokeWorld::new(&setup, &mut ShapeCache::default())
        .unwrap()
        .unwrap();
    let state = FrameState {
        frame: 0,
        bodies: setup
            .bodies
            .iter()
            .map(|b| BodyState {
                id: b.id,
                pose: b.start_pose,
                velocity: Velocity::default(),
                asleep: false,
            })
            .collect(),
        broken: Vec::new(),
        flips: Vec::new(),
        particles: Vec::new(),
        cloths: Vec::new(),
        mpms: Vec::new(),
        smokes: Vec::new(),
    };
    let mut grids = world.start();
    for frame in 2..=frames {
        world.step(&mut grids, &state, &state, frame);
    }
    (world, grids)
}

#[test]
fn projected_velocity_is_divergence_free() {
    let mut desc = domain(hot_source());
    desc.pressure_tolerance = 1.0e-6;
    desc.vorticity = 0.5;
    desc.closed_walls = [true, true, true, false, true, true];
    let setup = with_block(scene(desc, 8), [0.0, 0.55, 0.0]);
    let (world, grids) = step_world(&setup, 8);
    let d: Dims = world.runs[0].d;
    let g = &grids[0];
    let fastest = [&g.u, &g.v, &g.w]
        .iter()
        .flat_map(|f| f.iter())
        .fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(fastest > 0.1, "the air should move: {fastest}");
    // Solid voxels are left out of the flow (their faces carry the body).
    let solid: Vec<bool> = (0..d.cells())
        .map(|c| {
            let (i, j, k) = (c % d.n[0], (c / d.n[0]) % d.n[1], c / (d.n[0] * d.n[1]));
            let p = d.cell_centre(i, j, k);
            (0..3).all(|a| (p[a] - [0.0, 0.55, 0.0][a]).abs() <= 0.15)
        })
        .collect();
    assert!(solid.iter().any(|&s| s));
    let flow = outflow(&d, [&g.u, &g.v, &g.w], &solid);
    let worst = flow.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    assert!(worst < 1.0e-3 * fastest, "{worst} against {fastest}");
}

#[test]
fn smoke_flows_around_a_body_and_never_into_it() {
    let centre = [0.0, 0.55, 0.0];
    const FRAMES: i32 = 14;
    let setup = with_block(scene(domain(hot_source()), FRAMES), centre);
    let sim = run(setup, FRAMES);
    for frame in 1..=FRAMES {
        let f = smoke(&sim, frame);
        for (voxel, _) in f.voxels(SmokeChannel::Density) {
            let p = f.voxel_centre(voxel);
            let inside = (0..3).all(|a| (p[a] - centre[a]).abs() <= 0.15);
            assert!(!inside, "smoke inside the box at {p:?} on frame {frame}");
        }
    }
    // Some of it has gone round the box: beside it, above its bottom.
    let f = smoke(&sim, FRAMES);
    let beside: f64 = f
        .voxels(SmokeChannel::Density)
        .filter(|(v, _)| {
            let p = f.voxel_centre(*v);
            p[1] > 0.5 && (p[0].abs() > 0.15 || p[2].abs() > 0.15)
        })
        .map(|(_, d)| f64::from(d))
        .sum();
    assert!(beside > 0.0, "nothing beside the box");
}

#[test]
fn fuel_burns_above_ignition_into_flame_and_smoke() {
    let mut source = hot_source();
    source.density = 0.0;
    source.fuel = 4.0;
    source.temperature = 300.0;
    let mut desc = domain(source.clone());
    desc.fire = Some(FireSettings::default());
    let lit = run(scene(desc.clone(), 6), 6);
    let f = smoke(&lit, 6);
    assert!(f.total(SmokeChannel::Flame) > 0.0);
    assert!(f.total(SmokeChannel::Density) > 0.0, "burning makes smoke");
    // The same fuel without fire keeps all of it and makes nothing.
    desc.fire = None;
    let unlit = run(scene(desc.clone(), 6), 6);
    let g = smoke(&unlit, 6);
    assert_eq!(g.total(SmokeChannel::Flame), 0.0);
    assert_eq!(g.total(SmokeChannel::Density), 0.0);
    assert!(f.total(SmokeChannel::Fuel) < 0.5 * g.total(SmokeChannel::Fuel));
    // Below the ignition temperature nothing catches.
    desc.fire = Some(FireSettings::default());
    desc.sources[0].temperature = 100.0;
    let cold = run(scene(desc, 6), 6);
    assert_eq!(smoke(&cold, 6).total(SmokeChannel::Flame), 0.0);
}

#[test]
fn wind_pushes_the_plume_sideways() {
    let calm = run(scene(domain(hot_source()), 12), 12);
    let mut setup = scene(domain(hot_source()), 12);
    // Wind along +X: the force frame's Y axis turned onto X.
    let half = std::f32::consts::FRAC_1_SQRT_2;
    setup.forces.push(ForceDesc {
        id: ForceId(1),
        kind: ForceKind::Wind { speed: 3.0 },
        frame: Pose {
            position: [0.0; 3],
            rotation: [0.0, 0.0, -half, half],
        },
        strength: 2.0,
        per_mass: true,
        falloff: None,
        bodies: None,
        track: None,
    });
    let windy = run(setup, 12);
    let still = centroid(&smoke(&calm, 12))[0];
    let blown = centroid(&smoke(&windy, 12))[0];
    assert!(blown > still + 0.05, "{still} -> {blown}");
}

#[test]
fn bad_domains_are_refused() {
    let refused = |change: &dyn Fn(&mut SmokeDesc)| {
        let mut desc = domain(hot_source());
        change(&mut desc);
        matches!(
            scene(desc, 2).validate(),
            Err(PhysicsError::InvalidSetup(_))
        )
    };
    assert!(!refused(&|_| {}));
    assert!(refused(&|d| d.voxel_size = 0.0));
    assert!(refused(&|d| d.voxel_size = -0.1));
    assert!(refused(&|d| d.voxel_size = f32::NAN));
    assert!(refused(&|d| d.domain_max = d.domain_min));
    assert!(refused(&|d| d.domain_max[1] = -1.0));
    // 300³ voxels is past the cap.
    assert!(refused(&|d| d.voxel_size = 1.0 / 300.0));
    assert!(refused(
        &|d| d.sources[0].shape = SmokeShape::Sphere { radius: 0.0 }
    ));
    assert!(refused(&|d| d.sources[0].density = -1.0));
    assert!(refused(&|d| d.substeps = 0));
    assert!(refused(&|d| d.pressure_iterations = 0));
    assert!(refused(&|d| d.fire = Some(FireSettings {
        burn_rate: 0.0,
        ..FireSettings::default()
    })));
    // A smoke domain can't share its id with a body.
    let mut setup = with_block(scene(domain(hot_source()), 2), [0.0; 3]);
    setup.smokes[0].id = SmokeId(BLOCK);
    assert!(setup.validate().is_err());
    // Without smoke the setup (and its hash) is as before stage 9.
    let mut plain = scene(domain(hot_source()), 2);
    plain.smokes.clear();
    assert!(!serde_json::to_string(&plain).unwrap().contains("smokes"));
}

/// A busy scene: fire, swirl, a body in the way.
fn busy() -> SimSetup {
    let mut source = hot_source();
    source.fuel = 3.0;
    let mut desc = domain(source);
    desc.fire = Some(FireSettings::default());
    desc.vorticity = 0.6;
    desc.output_velocity = true;
    let mut setup = with_block(scene(desc, 10), [0.1, 0.6, 0.0]);
    setup.settings.checkpoint_interval = 3;
    setup
}

fn bytes(sim: &Simulation, frames: std::ops::RangeInclusive<i32>) -> Vec<Vec<u8>> {
    frames
        .map(|f| postcard::to_stdvec(&sim.frame(f).unwrap().state.smokes).unwrap())
        .collect()
}

#[test]
fn reruns_are_bit_for_bit_the_same() {
    let a = run(busy(), 10);
    let b = run(busy(), 10);
    assert_eq!(bytes(&a, 1..=10), bytes(&b, 1..=10));
    assert!(!smoke(&a, 10).velocity.is_empty());
}

#[test]
fn saved_and_resumed_runs_match_a_straight_run() {
    let straight = run(busy(), 10);
    let dir = scratch("smoke-resume");
    let path = dir.join("smoke.opsim");
    let first = run(busy(), 6);
    first.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, busy()).unwrap();
    assert_eq!(bytes(&loaded, 1..=6), bytes(&straight, 1..=6));
    loaded
        .advance_to(10, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(bytes(&loaded, 1..=10), bytes(&straight, 1..=10));
    // A cancelled run resumes from where it stopped.
    let mut stopped = Simulation::new(busy()).unwrap();
    let cancel = AtomicBool::new(false);
    stopped
        .advance_to(10, &cancel, |p| {
            if p.done == 5 {
                cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        })
        .unwrap();
    stopped
        .advance_to(10, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(bytes(&stopped, 1..=10), bytes(&straight, 1..=10));
    let _ = std::fs::remove_dir_all(dir);
}

/// Per-frame cost on bigger grids. Opt-in:
/// `cargo test --release -p operandi-physics smoke_speed_probe -- --ignored --nocapture`
#[test]
#[ignore = "timing probe; run with --release --ignored"]
fn smoke_speed_probe() {
    for n in [32u32, 64] {
        let mut source = hot_source();
        source.fuel = 3.0;
        let mut desc = domain(source);
        desc.voxel_size = 1.0 / n as f32;
        desc.fire = Some(FireSettings::default());
        let frames = 24;
        let setup = with_block(scene(desc, frames), [0.1, 0.6, 0.0]);
        let mut sim = Simulation::new(setup).unwrap();
        let t = std::time::Instant::now();
        sim.advance_to(frames, &AtomicBool::new(false), |_| {})
            .unwrap();
        let ms = t.elapsed().as_secs_f64() * 1000.0 / f64::from(frames - 1);
        let f = smoke(&sim, frames);
        println!(
            "{n}³: {ms:.1} ms a frame; active box {:?}, {} voxels",
            f.active_dims(),
            f.active_len()
        );
    }
}
