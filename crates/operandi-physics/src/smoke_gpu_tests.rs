//! Smoke advection on the graphics card (`smoke_gpu.rs`) against the CPU
//! path: the plume ends up in the same place, the same input gives the
//! same bits twice, and the cache says which path made it.
//!
//! Without a graphics card that can compute, each test says so and passes.

use std::sync::atomic::AtomicBool;

use crate::solver::ComputePath;
use crate::test_scenes::*;
use crate::*;

const SMOKE: u64 = 900;

/// Hot smoke and fire rising in a 1 m box of 20 voxels a side.
fn scene(compute: Compute) -> SimSetup {
    let mut source = SmokeSource::new(
        SmokeShape::Sphere { radius: 0.12 },
        Pose::at([0.0, 0.2, 0.0]),
    );
    source.fuel = 3.0;
    let mut desc = SmokeDesc::new(SmokeId(SMOKE), [-0.5, 0.0, -0.5], [0.5, 1.0, 0.5], 0.05);
    desc.sources.push(source);
    desc.fire = Some(FireSettings::default());
    let mut settings = settings(12);
    settings.compute = compute;
    SimSetup {
        settings,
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

fn run(compute: Compute) -> Simulation {
    let mut sim = Simulation::new(scene(compute)).unwrap();
    sim.advance_to(12, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn frame(sim: &Simulation) -> SmokeFrame {
    sim.frame(12).unwrap().state.smokes[0].clone()
}

/// Where the smoke is, weighted by density, and how much there is.
fn centre_and_total(f: &SmokeFrame) -> ([f32; 3], f32) {
    let n = f.active_dims();
    let (mut sum, mut total) = ([0.0f32; 3], 0.0f32);
    for (c, &d) in f.density.iter().enumerate() {
        let ijk = [
            c % n[0] as usize,
            (c / n[0] as usize) % n[1] as usize,
            c / (n[0] * n[1]) as usize,
        ];
        for a in 0..3 {
            sum[a] += d * (ijk[a] as f32 + f.active_min[a] as f32);
        }
        total += d;
    }
    (sum.map(|s| s / total.max(1.0e-9)), total)
}

fn on_gpu() -> bool {
    let gpu = crate::smoke_gpu::smoke_gpu().is_some();
    if !gpu {
        println!("no graphics card that can compute here; smoke stays on the CPU");
    }
    gpu
}

#[test]
fn smoke_on_the_card_matches_the_cpu() {
    if !on_gpu() {
        return;
    }
    let cpu = frame(&run(Compute::Cpu));
    let gpu_sim = run(Compute::Gpu);
    assert!(matches!(gpu_sim.compute_path(), ComputePath::Gpu { .. }));
    let gpu = frame(&gpu_sim);
    let (cc, ct) = centre_and_total(&cpu);
    let (gc, gt) = centre_and_total(&gpu);
    // Rounding differs (fused multiply-adds), and a plume amplifies it a
    // little; it must stay the same plume.
    assert!((ct - gt).abs() <= 0.02 * ct, "{ct} {gt}");
    for a in 0..3 {
        assert!((cc[a] - gc[a]).abs() <= 0.25, "{cc:?} {gc:?}");
    }
}

#[test]
fn smoke_on_the_card_is_the_same_twice() {
    if !on_gpu() {
        return;
    }
    let a = frame(&run(Compute::Gpu));
    let b = frame(&run(Compute::Gpu));
    assert_eq!(a, b);
}
