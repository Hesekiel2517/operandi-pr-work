//! Particle Surface frame cache (physics stage 11): a frame shown again is
//! the same mesh, a surface hidden in the viewport isn't built there, and
//! frames built ahead on a worker are what the frame then shows. The cache
//! is shared by every test in the program; its entries are keyed by what
//! they are built from, so tests never clear it.
use std::sync::atomic::AtomicBool;

use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::physics_surface_cache::PrebuildEnd;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

/// A liquid block with a Particle Surface, simulated to `frames`; the
/// surface's id. `x` places the block, so tests don't share frames.
fn liquid(e: &mut Editor, x: f64, frames: i64) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.4))
        .unwrap()
        .into();
    item.transform.translation = dvec3(x, 1., 0.);
    let block = item.id;
    ok(
        e,
        &format!("operandi.physics.continuum.make item:{block} type:liquid"),
    );
    ok(
        e,
        &format!(
            "operandi.physics.continuum.set item:{block} attr:domain value:[{},0,-0.6,{},1.4,0.6]",
            x - 0.6,
            x + 0.6
        ),
    );
    ok(e, &format!("operandi.physics.surface.add item:{block}"));
    ok(e, &format!("operandi.physics.simulate frame:{frames}"));
    e.scene.particle_surfaces().next().unwrap().id
}

const DISPLAY: Purpose = Purpose::Display { base_edit: None };

#[test]
fn a_frame_shown_again_is_the_same_mesh() {
    let mut e = Editor::default();
    let s = liquid(&mut e, 10., 6);
    go_to(&mut e, 6);
    let stamp = |e: &Editor| e.evaluated(DISPLAY).item(s).unwrap().mesh.stamp();
    let first = stamp(&e);
    assert!(e.evaluated(DISPLAY).item(s).unwrap().mesh.faces.len() > 100);
    assert_eq!(stamp(&e), first, "drawn again: nothing rebuilt or uploaded");
    go_to(&mut e, 5);
    assert_ne!(stamp(&e), first);
    go_to(&mut e, 6);
    assert_eq!(stamp(&e), first, "back on frame 6: from the cache");
}

#[test]
fn a_hidden_surface_is_not_built_for_the_viewport() {
    let mut e = Editor::default();
    let s = liquid(&mut e, 20., 4);
    go_to(&mut e, 4);
    e.scene.item_mut(s).unwrap().visible = false;
    let faces = |e: &Editor, p: Purpose| e.evaluated(p).item(s).unwrap().mesh.faces.len();
    assert_eq!(faces(&e, DISPLAY), 0, "its own empty mesh");
    assert!(
        faces(&e, Purpose::Final) > 100,
        "render and export still get it"
    );
    assert!(e.surface_prebuild().is_none(), "nothing to build ahead");
}

#[test]
fn frames_built_ahead_are_the_frames_shown() {
    let mut e = Editor::default();
    let s = liquid(&mut e, 30., 8);
    go_to(&mut e, 1);
    let prebuild = e.surface_prebuild().expect("a shown surface");
    assert!(
        !prebuild.jobs(5).unwrap().is_empty(),
        "frame 5 not built yet"
    );
    let stop = AtomicBool::new(false);
    assert_eq!(prebuild.run(2..=3, 10, &stop), PrebuildEnd::Done);
    assert_eq!(prebuild.run(2..=8, 2, &stop), PrebuildEnd::Built(2));
    assert_eq!(prebuild.run(2..=8, 10, &stop), PrebuildEnd::Done);
    for frame in 2..=8 {
        assert!(prebuild.jobs(frame).unwrap().is_empty(), "frame {frame}");
    }
    go_to(&mut e, 5);
    let ahead = prebuild.jobs(5).unwrap();
    assert!(ahead.is_empty());
    let shown = e.evaluated(DISPLAY);
    assert!(shown.item(s).unwrap().mesh.faces.len() > 100);
}
