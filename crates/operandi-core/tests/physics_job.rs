//! A Simulate job (`SimulateJob::run`): it steps the earliest frame not
//! simulated yet, one frame a turn, so a setup changed under it starts
//! again at its first stale frame, and its progress counts the frames
//! simulated now.
#![cfg(feature = "physics")]
use std::sync::atomic::{AtomicBool, Ordering};

use glam::{DVec3, dvec3};
use operandi_core::physics_runtime::FrameStatus;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn add_box(e: &mut Editor, name: &str, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

/// A box above a ground collider, frames 0 to 30: the editor and the box.
fn drop_scene() -> (Editor, u64) {
    let mut e = Editor::default();
    let ground = add_box(&mut e, "Ground", dvec3(0., -0.5, 0.), dvec3(20., 1., 20.));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{ground}"),
    );
    let body = add_box(&mut e, "Box", dvec3(0., 3., 0.), DVec3::ONE);
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{body}"));
    ok(&mut e, "operandi.physics.solver.set attr:end value:30");
    (e, body)
}

/// Every frame's status in the first solver's cache, from its start on.
fn statuses(e: &Editor) -> Vec<FrameStatus> {
    let bars = e.physics_cache_bars();
    bars.into_iter().next().expect("a cache bar").frames
}

#[test]
fn progress_counts_the_frames_simulated_now() {
    let (mut e, _) = drop_scene();
    ok(&mut e, "operandi.physics.simulate frame:10");
    let job = e.physics_job(None).unwrap();
    assert_eq!(job.total(), 30);
    let before = job.progress();
    assert_eq!((before.done, before.total), (10, 30), "before it runs");
    let mut seen = Vec::new();
    job.run(&AtomicBool::new(false), |p| seen.push((p.done, p.total)))
        .unwrap();
    let expected: Vec<(u32, u32)> = (11..=30).map(|done| (done, 30)).collect();
    assert_eq!(seen, expected, "the ten frames done before count");
}

/// The window can read the cache between any two frames only when each
/// turn steps one: after an edit at frame 10 the run goes on at frame 1.
#[test]
fn a_setup_changed_under_a_run_starts_again_frame_by_frame() {
    let (mut e, body) = drop_scene();
    let job = e.physics_job(None).unwrap();
    let mut seen = Vec::new();
    let mut edited = false;
    job.run(&AtomicBool::new(false), |p| {
        seen.push(p.done);
        if p.done == 10 && !edited {
            edited = true;
            ok(
                &mut e,
                &format!("operandi.physics.set item:{body} attr:density value:500"),
            );
            e.physics_sync();
            assert_eq!(statuses(&e)[10], FrameStatus::Stale);
        }
    })
    .unwrap();
    let expected: Vec<u32> = (1..=10).chain(1..=30).collect();
    assert_eq!(seen, expected);
    assert!(statuses(&e).iter().all(|&s| s == FrameStatus::Valid));
}

#[test]
fn a_cancelled_run_keeps_the_frames_it_finished() {
    let (mut e, _) = drop_scene();
    let job = e.physics_job(None).unwrap();
    let cancel = AtomicBool::new(false);
    job.run(&cancel, |p| cancel.store(p.done == 5, Ordering::Relaxed))
        .unwrap();
    let frames = statuses(&e);
    assert!(frames[..=5].iter().all(|&s| s == FrameStatus::Valid));
    assert!(frames[6..].iter().all(|&s| s == FrameStatus::Missing));
    // The next run carries on from there.
    let job = e.physics_job(None).unwrap();
    let mut first = None;
    job.run(&AtomicBool::new(false), |p| {
        first.get_or_insert(p.done);
    })
    .unwrap();
    assert_eq!(first, Some(6));
}
