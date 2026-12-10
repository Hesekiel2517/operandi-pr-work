//! The render bridge polling an Instancer driven by two generated particle frames.
use super::*;
use operandi_core::physics_particles::{ParticlePoints, PointData};

pub(super) const LABEL: &str = "instancers_particles";
pub(super) const ACTIONS: &[&str] = &["first_snapshot", "still_snapshot", "changed_snapshot"];

/// The larger liquid caches reported in #1032 reached 200,000 particles.
const PARTICLES: usize = 200_000;
/// Repeated queries on an already evaluated frame.
const POLLS: usize = 5;

fn points(id: u64, count: usize, offset: f64) -> ParticlePoints {
    let positions = (0..count)
        .map(|i| {
            glam::dvec3(
                (i % 100) as f64,
                (i / 100 % 100) as f64,
                (i / 10_000) as f64 + offset,
            )
        })
        .collect();
    let data = PointData {
        positions,
        ..Default::default()
    };
    ParticlePoints::new([(id, (std::sync::Arc::new(data), glam::DMat4::IDENTITY))].into())
}

fn record(e: &Editor, name: &str, polls: usize) -> String {
    let start = Instant::now();
    let watch = PeakWatch::start();
    let mut samples = Vec::with_capacity(polls);
    let mut answer = String::new();
    for _ in 0..polls {
        let poll = Instant::now();
        answer =
            operandi_core::command_exec::answer(e, "operandi.scene.snapshot", &Default::default())
                .expect("snapshot query")
                .expect("valid snapshot");
        samples.push(poll.elapsed().as_secs_f64() * 1000.);
    }
    Measured {
        seconds: start.elapsed().as_secs_f64() / polls as f64,
        frames: samples,
        peak_mb: watch.take() as f64 / MB,
        ..Default::default()
    }
    .write(LABEL, name);
    println!("INSTANCERS {name} answer_bytes={}", answer.len());
    answer
}

fn check(answer: &str, count: usize, offset: f64) {
    let value: serde_json::Value = serde_json::from_str(answer).expect("snapshot JSON");
    let scatters = value["scatters"].as_array().expect("scatters");
    assert_eq!(scatters.len(), 1);
    let matrices = scatters[0]["matrices"].as_array().expect("matrix rows");
    assert_eq!(matrices.len(), count);
    assert_eq!(matrices[0][3][2].as_f64(), Some(offset));
}

pub(super) fn run() {
    let scale: f64 = std::env::var("OPERANDI_HUGE_SCALE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1.);
    let count = ((PARTICLES as f64 * scale).round() as usize).max(1);
    let mut e = Editor::default();
    e.scene.new_mesh().expect("prototype item");
    let prototype = e.scene.active_mut().expect("prototype");
    prototype.mesh = operandi_core::cube_geometry(DVec3::ZERO, DVec3::splat(0.1))
        .expect("cube")
        .into();
    let prototype = prototype.id;
    let system = e.scene.add_particles().expect("particles");
    let instancer = e.scene.add_replicator().expect("Instancer");
    let config = e
        .scene
        .item_mut(instancer)
        .unwrap()
        .replicator
        .as_mut()
        .unwrap();
    config.point_source = system;
    config.prototype = prototype;

    println!(
        "HUGE {LABEL} machine os={} cpus={} memory_figure={}",
        std::env::consts::OS,
        std::thread::available_parallelism().map_or(0, std::num::NonZero::get),
        process_memory::NOW_NAME,
    );
    println!("HUGE {LABEL} generated particles={count}");
    e.scene.particle_points = points(system, count, 0.);
    check(&record(&e, ACTIONS[0], 1), count, 0.);
    check(&record(&e, ACTIONS[1], POLLS), count, 0.);
    e.scene.particle_points = points(system, count, 1.);
    check(&record(&e, ACTIONS[2], 1), count, 1.);
}
