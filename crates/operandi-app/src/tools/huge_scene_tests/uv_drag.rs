//! An optional split-view UV Move probe for scripts/huge-scene-test.sh --scenes uv.
use super::*;
use crate::commands::wiring_sweep_tests::{SIZE, Shooter};
use crate::tests::{draw, pointer};
use crate::uv_view::speed_tests::{ISLAND, big_uv_grid};

/// A 201-square grid has 25 islands. Its upper right island is a single
/// quad with four UV vertices, disconnected in UV at both interior seams.
const FULL_ISLANDS_PER_SIDE: u32 = 4;
pub(super) const LABEL: &str = "uv_islands";

fn frame(a: &mut Operandi, ctx: &Context, target: &Shooter, events: Vec<Event>) -> f64 {
    let t = Instant::now();
    let out = draw(a, ctx, SIZE, events);
    target.paint(ctx, out);
    target
        .state
        .device
        .poll(egui_wgpu::wgpu::PollType::wait_indefinitely())
        .unwrap();
    t.elapsed().as_secs_f64() * 1000.
}

fn record(
    a: &mut Operandi,
    target: &Shooter,
    name: &str,
    action: impl FnOnce(&mut Operandi) -> Vec<f64>,
) {
    let start = Instant::now();
    let watch = PeakWatch::start();
    let before = a.rebuild_totals();
    let uv_bytes = crate::uv_view::UPLOAD_BYTES.get();
    let calls = draw_calls(a);
    let frames = action(a);
    let after = a.rebuild_totals();
    let uv_bytes = crate::uv_view::UPLOAD_BYTES.get() - uv_bytes;
    // Four moved UVs need only the selected fill and adjacent segments
    // (312 bytes per step on this grid). Leave room for vertex layout changes.
    const MAX_UPLOAD_PER_MOVE: u64 = 1024;
    if name == "move" {
        assert!(
            uv_bytes <= MAX_UPLOAD_PER_MOVE * frames.len() as u64,
            "UV Move uploaded {uv_bytes} bytes"
        );
    }
    println!(
        "UV {name} uv_uploaded_bytes={uv_bytes} 3d_mesh_builds={} topology={} picking={}",
        after.gpu_meshes - before.gpu_meshes,
        after.topology - before.topology,
        after.picking - before.picking
    );
    Measured {
        seconds: start.elapsed().as_secs_f64(),
        draws: Some((draw_calls(a) - calls) as f64 / frames.len() as f64),
        frames,
        peak_mb: watch.take() as f64 / MB,
        card_mb: crate::gpu_memory::sample(&target.state).map(|s| s.used as f64 / MB),
        uploaded_mb: (after.uploaded - before.uploaded) as f64 / MB,
        written_mb: 0.,
    }
    .write(LABEL, name);
}

pub(super) fn run() {
    let scale: f64 = std::env::var("OPERANDI_HUGE_SCALE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1.);
    let blocks = ((FULL_ISLANDS_PER_SIDE as f64 * scale.sqrt()).round() as u32).max(1);
    let side = blocks * ISLAND + 1;
    let mesh = big_uv_grid(side);
    let face = mesh.faces.len() - 1;
    let uv = |a: &Operandi, f: usize| {
        a.editor.scene.active().unwrap().mesh.uv_maps["Texture"][f][0].unwrap()
    };
    let target = Shooter::new().expect("graphics device");
    println!(
        "HUGE {LABEL} machine os={} {}",
        std::env::consts::OS,
        process_memory::card_description(&target.state.adapter.get_info())
    );
    println!(
        "HUGE {LABEL} generated quads={} islands={} selected_quads=1 selected_uvs=4",
        mesh.faces.len(),
        (blocks + 1).pow(2)
    );
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    target.attach(&mut a);
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh = mesh.into();
    a.execute("layout.restore UV");
    a.run(Command::Mode(Mode::Polygon));
    a.run(Command::Select {
        item: a.editor.scene.active().unwrap().id,
        hit: operandi_core::Component::Polygon(face as u32),
        replace: true,
        remove: false,
    });
    frame(&mut a, &ctx, &target, vec![]);
    let view = *a.uv_views.keys().next().expect("UV layout");
    a.activate_view(view);
    a.run(Command::Activate(Tool::Move));
    frame(&mut a, &ctx, &target, vec![]);
    let v = &a.uv_views[&view];
    let zoom = v.zoom;
    let start = v.to_screen(v.rect, a.uv_tool_pivot().expect("UV Move")) + vec2(32., 0.);
    assert!(v.rect.contains(start + vec2(42., 0.)));
    let (original, neighbour) = (uv(&a, face), uv(&a, face - 1));
    record(&mut a, &target, "idle", |a| {
        (0..DRAG_FRAMES)
            .map(|_| frame(a, &ctx, &target, vec![Event::PointerMoved(start)]))
            .collect()
    });
    frame(
        &mut a,
        &ctx,
        &target,
        vec![pointer(start, true, Modifiers::NONE)],
    );
    let movement = |a: &mut Operandi, dx: f32| {
        let ms = frame(
            a,
            &ctx,
            &target,
            vec![Event::PointerMoved(start + vec2(dx, 0.))],
        );
        let delta = uv(a, face) - original;
        assert!(
            (delta.x - f64::from(dx) / zoom).abs() < 1e-5 && delta.y.abs() < 1e-9,
            "{delta:?} after {dx} px: {}",
            a.status
        );
        assert_eq!(uv(a, face - 1), neighbour);
        ms
    };
    // Cross egui's drag threshold in the first sample.
    record(&mut a, &target, "first_move", |a| vec![movement(a, 10.)]);
    record(&mut a, &target, "move", |a| {
        (1..=DRAG_FRAMES)
            .map(|k| movement(a, 10. + k as f32))
            .collect()
    });
    frame(
        &mut a,
        &ctx,
        &target,
        vec![pointer(
            start + vec2(10. + DRAG_FRAMES as f32, 0.),
            false,
            Modifiers::NONE,
        )],
    );
    a.run(Command::Drop);
    let moved = uv(&a, face);
    a.run(Command::Undo);
    assert_eq!(uv(&a, face), original);
    a.run(Command::Redo);
    assert_eq!(uv(&a, face), moved);
}
