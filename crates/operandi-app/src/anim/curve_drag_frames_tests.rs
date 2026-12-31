//! Dragging a key in the graph editor while the 3D view follows it: a
//! frame of the drag draws the moved items from the geometry they have,
//! as a scrub does. Timings (opt-in; the scene is
//! `animated_scene_frames_tests::shot`, a moving group with every mesh
//! under it):
//! `cargo test --release -p operandi-app curve_drag_frames -- --ignored --nocapture`
use crate::anim::animated_scene_frames_tests::shot;
use crate::perf_drags_tests::{Bench, ms, report};
use crate::tests::pointer;
use crate::*;
use operandi_core::animation::ChannelKey;

/// The graph editor's size in these tests.
const GRAPH: Vec2 = vec2(1200., 340.);
/// How often the timed drag's frames come (a 60 Hz display).
const DISPLAY_FRAME: std::time::Duration = std::time::Duration::from_micros(16_667);

/// One frame of the graph editor in a window of its own, with `events`.
fn graph(a: &mut Operandi, ctx: &Context, events: Vec<Event>) {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, GRAPH)),
        events,
        ..Default::default()
    };
    let _ = ctx.run(raw, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.graph_editor_ui(ui));
    });
}

/// `shot` at frame 50 with the group's keys there under the pointer, the
/// button down on pos.X's. Returns the graph's context and that point.
fn grab(b: &Bench, a: &mut Operandi) -> (Context, Pos2) {
    let ship = a.editor.scene.items[0].id;
    a.run(Command::SelectItem(Some(ship)));
    let x = ChannelKey::new(ship, "pos.X");
    a.execute(&format!("operandi.channel.select channel:{}", x.text()));
    a.execute("operandi.time.set frame:50");
    // The frame that shows the new time leaves small meshes to settle at
    // their places over the next ones (`Resident::begin_frame`).
    b.frame(a, vec![]);
    while {
        b.frame(a, vec![]);
        a.resident_cache.deferred()
    } {}
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..3 {
        graph(a, &ctx, vec![]);
    }
    let at = a.graph_key_screen_pos(&x, 50.).expect("the key shows");
    graph(a, &ctx, vec![Event::PointerMoved(at)]);
    graph(a, &ctx, vec![pointer(at, true, Modifiers::NONE)]);
    b.frame(a, vec![]);
    (ctx, at)
}

/// A drag frame rebuilds no mesh: the items move through their matrices.
#[test]
fn a_curve_drag_reuses_the_meshes_geometry() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        return;
    };
    drop(state);
    let (b, mut a) = shot(12, 40);
    let (ctx, at) = grab(&b, &mut a);
    let child = a.editor.scene.items[1].id;
    let place = |a: &Operandi| a.editor.scene.world_matrix(child).unwrap();
    let (builds, before) = (a.rebuild_totals().gpu_meshes, place(&a));
    for k in 1..=5 {
        let p = at - vec2(0., 10. * k as f32);
        graph(&mut a, &ctx, vec![Event::PointerMoved(p)]);
        b.frame(&mut a, vec![]);
    }
    assert_ne!(place(&a), before, "the group moved");
    assert_eq!(a.rebuild_totals().gpu_meshes, builds, "no rebuilds");
}

#[test]
#[ignore = "opt-in whole-frame timings; run in release with --nocapture"]
fn curve_drag_frames() {
    let number = |name: &str, default| {
        std::env::var(name)
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(default)
    };
    let meshes = number("OPERANDI_CURVE_DRAG_MESHES", 191);
    let side = number("OPERANDI_CURVE_DRAG_SIDE", 64) as u32;
    let (b, mut a) = shot(meshes, side);
    println!(
        "PERF {meshes} meshes, {} polygons",
        meshes * (side * side) as usize
    );
    let (ctx, at) = grab(&b, &mut a);
    let mut still: Vec<f64> = (0..10).map(|_| b.frame(&mut a, vec![])).collect();
    report("curve_drag/still_frame", &mut still);
    // Each step split: the graph's own frame, which works out what the
    // drag leaves, and the main window's, with the 3D view.
    let mut in_graph = Vec::new();
    let mut step = |a: &mut Operandi, events| {
        let t = std::time::Instant::now();
        graph(a, &ctx, events);
        in_graph.push(ms(t));
        let took = b.frame(a, vec![]);
        // A drag's frames come no faster than the display's.
        std::thread::sleep(DISPLAY_FRAME.saturating_sub(t.elapsed()));
        took
    };
    // Frames that moved the 3D view, and the ones a heavy scene leaves to
    // the graph (drag_pace.rs).
    let (mut moved, mut plain) = (Vec::new(), Vec::new());
    for k in 1..=30 {
        let revision = a.editor.revision;
        let to = at - vec2(0., 3. * k as f32);
        let took = step(&mut a, vec![Event::PointerMoved(to)]);
        if a.editor.revision == revision {
            plain.push(took);
        } else {
            moved.push(took);
        }
    }
    let end = at - vec2(0., 90.);
    let drop = step(&mut a, vec![pointer(end, false, Modifiers::NONE)]);
    crate::perf_drags_tests::one("curve_drag/graph_drop", in_graph.pop().unwrap());
    crate::perf_drags_tests::one("curve_drag/drop_frame", drop);
    report("curve_drag/graph", &mut in_graph);
    if !moved.is_empty() {
        report("curve_drag/moved_view", &mut moved);
    }
    if !plain.is_empty() {
        report("curve_drag/graph_only", &mut plain);
    }
    let mut settle = Vec::new();
    while a.resident_cache.deferred() && settle.len() < 300 {
        settle.push(b.frame(&mut a, vec![]));
    }
    if !settle.is_empty() {
        report("curve_drag/settling", &mut settle);
    }
}
