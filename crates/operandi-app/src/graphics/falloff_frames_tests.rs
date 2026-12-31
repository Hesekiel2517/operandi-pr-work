//! Whole-frame timings with a falloff on, on generated big meshes: how much
//! its shading costs while nothing changes, in a paint selection, in a drag
//! of the falloff's handle and in a Move drag.
use crate::perf_drags_tests::{Bench, drag, one, report};
use crate::*;
use glam::DVec3;
use operandi_core::{LinearFalloff, Mesh};

/// A flat grid of `side` × `side` quads, 1 m wide, centred on the origin.
fn grid(side: u32) -> Mesh {
    let row = side + 1;
    let at = |i: u32| f64::from(i) / f64::from(side) - 0.5;
    let mut mesh = Mesh {
        vertices: (0..row * row)
            .map(|i| DVec3::new(at(i % row), 0., at(i / row)))
            .collect(),
        ..Default::default()
    };
    *mesh.faces = (0..side * side)
        .map(|k| {
            let a = k / side * row + k % side;
            operandi_core::Face {
                vertices: vec![a, a + row, a + row + 1, a + 1],
                uv: None,
                material: "Default".into(),
                smooth: false,
                part: None,
                material_label: None,
            }
        })
        .collect();
    mesh
}

fn linear(end: f64) -> Falloff {
    Falloff::Linear(LinearFalloff {
        start: DVec3::new(-0.5, 0., 0.),
        end: DVec3::new(end, 0., 0.),
        ..Default::default()
    })
}

/// Draws until nothing is being built behind the frames; the milliseconds
/// it took.
fn built(b: &Bench, a: &mut Operandi) -> f64 {
    let start = std::time::Instant::now();
    while a.resident_cache.building_behind() {
        std::thread::sleep(std::time::Duration::from_millis(5));
        b.frame(a, vec![]);
    }
    start.elapsed().as_secs_f64() * 1000.
}

/// Whole-frame times on a big mesh with a falloff on, on a real graphics
/// card: `cargo test --release -p operandi-app falloff_big_mesh_frames --
/// --ignored --nocapture`. OPERANDI_FALLOFF_SIDES picks the grids (quads
/// along a side); OPERANDI_FALLOFF_AS_APP builds giant meshes behind the
/// frames, as the app does (tests build them in the frame);
/// OPERANDI_FALLOFF_MARKS times a wireframe view, with the falloff's dots
/// and Show Edge lines.
#[test]
#[ignore = "opt-in whole-frame timings; run in release with --nocapture"]
fn falloff_big_mesh_frames() {
    let sides = std::env::var("OPERANDI_FALLOFF_SIDES").unwrap_or("140,315,700,1000".into());
    for side in sides.split(',').map(|s| s.parse::<u32>().unwrap()) {
        let state = crate::performance_tests::headless_gpu().expect("graphics device");
        let ctx = Context::default();
        theme::install(&ctx);
        ctx.data_mut(|d| d.insert_temp(Id::new("simulation-scale"), 2f32));
        let b = Bench {
            ctx,
            device: state.device.clone(),
            size: vec2(1440., 900.),
        };
        let mut a = Operandi::empty();
        a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
        if std::env::var_os("OPERANDI_FALLOFF_AS_APP").is_some() {
            a.gpu_memory.fill.time = Some(crate::gpu_memory::FILL_TIME);
        }
        let marks = std::env::var_os("OPERANDI_FALLOFF_MARKS").is_some();
        if marks {
            let wireframe = crate::view_display::Style::Wireframe;
            a.display.set_style(wireframe, false);
        }
        a.camera.view = crate::camera::View::Perspective;
        a.editor.scene.new_mesh().unwrap();
        a.editor.scene.active_mut().unwrap().mesh = grid(side).into();
        a.run(Command::Mode(Mode::Polygon));
        for _ in 0..3 {
            b.frame(&mut a, vec![]);
        }
        built(&b, &mut a);
        let points = a.editor.scene.active().unwrap().mesh.vertices.len();
        for on in [false, true] {
            let name = format!("{points}/{}", if on { "falloff" } else { "no_falloff" });
            if on {
                a.run(Command::SpatialFalloff(Some(linear(0.5))));
                one(&format!("{name}/turn_on"), b.frame(&mut a, vec![]));
                println!("PERF {name}/shading_shows {}", a.falloff_tint().is_some());
                let waited = built(&b, &mut a);
                println!("PERF {name}/turn_on_built_behind {waited:.1} ms");
            }
            // Settled: later frames only show what is there.
            for _ in 0..5 {
                b.frame(&mut a, vec![]);
            }
            let mut orbit: Vec<f64> = (0..30)
                .map(|_| {
                    a.camera.yaw += 0.02;
                    b.frame(&mut a, vec![])
                })
                .collect();
            report(&format!("{name}/orbit"), &mut orbit);
            // One more polygon each frame, as a paint selection does.
            a.editor.selection_start = Some(Box::new(a.editor.scene.clone()));
            let mut select: Vec<f64> = (0..15)
                .map(|k| {
                    a.editor.scene.selection.faces = (0..=k).collect();
                    b.frame(&mut a, vec![])
                })
                .collect();
            report(&format!("{name}/paint_select"), &mut select);
            a.editor.selection_start = None;
            one(
                &format!("{name}/paint_select_release"),
                b.frame(&mut a, vec![]),
            );
            a.editor.scene.selection.faces = Default::default();
            b.frame(&mut a, vec![]);
            if on {
                a.editor.begin_falloff_edit();
                let mut edit: Vec<f64> = (0..15)
                    .map(|k| {
                        a.editor.spatial_falloff = Some(linear(0.5 - f64::from(k) * 0.02));
                        b.frame(&mut a, vec![])
                    })
                    .collect();
                a.editor.finish_falloff_edit();
                report(&format!("{name}/falloff_handle_drag"), &mut edit);
                one(
                    &format!("{name}/falloff_handle_release"),
                    b.frame(&mut a, vec![]),
                );
            }
            a.activate(Tool::Move);
            let (mut times, release) = drag(&b, &mut a, 20);
            report(&format!("{name}/move_drag"), &mut times);
            one(&format!("{name}/move_release"), release);
            a.run(Command::Drop);
            a.run(Command::Undo);
            b.frame(&mut a, vec![]);
        }
        if marks {
            show_edge_orbit(&b, &mut a, points);
        }
    }
}

/// A turning view with a dot on every point and a line along every edge.
fn show_edge_orbit(b: &Bench, a: &mut Operandi, points: usize) {
    a.editor.scene.selection.faces = vec![0].into();
    a.run(Command::SpatialFalloff(Some(Falloff::SoftSelection(
        operandi_core::SoftSelectionFalloff {
            radius: 10.,
            connectivity: false,
            show_edge: true,
            ..Default::default()
        },
    ))));
    let name = format!("{points}/show_edge");
    one(&format!("{name}/turn_on"), b.frame(a, vec![]));
    built(b, a);
    for _ in 0..5 {
        b.frame(a, vec![]);
    }
    let mut orbit: Vec<f64> = (0..30)
        .map(|_| {
            a.camera.yaw += 0.02;
            b.frame(a, vec![])
        })
        .collect();
    report(&format!("{name}/orbit"), &mut orbit);
}

/// What a falloff's shading costs in graphics memory: a big mesh being
/// edited among 60 others, with no falloff, then with one: the mesh's bytes
/// on the card and how many meshes the memory watch shows as boxes.
/// OPERANDI_GPU_BUDGET_MB pretends to a smaller card.
#[test]
#[ignore = "opt-in; needs a graphics card, run in release with --nocapture"]
fn falloff_memory_among_other_meshes() {
    const OTHERS: u32 = 60;
    let state = crate::performance_tests::headless_gpu().expect("graphics device");
    let ctx = Context::default();
    theme::install(&ctx);
    let b = Bench {
        ctx,
        device: state.device.clone(),
        size: vec2(1440., 900.),
    };
    let mut a = Operandi::empty();
    a.gpu_memory.fill.time = Some(crate::gpu_memory::FILL_TIME);
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state.clone()));
    a.camera.view = crate::camera::View::Perspective;
    for k in 0..OTHERS {
        a.editor.scene.new_mesh().unwrap();
        let item = a.editor.scene.active_mut().unwrap();
        item.mesh = grid(200).into();
        item.transform.translation = DVec3::new(f64::from(k % 10) - 5., 0.2, f64::from(k / 10));
    }
    a.editor.scene.new_mesh().unwrap();
    let big = a.editor.scene.active_mut().unwrap();
    big.mesh = grid(1000).into();
    let id = big.id;
    a.run(Command::Mode(Mode::Polygon));
    for on in [false, true] {
        if on {
            a.run(Command::SpatialFalloff(Some(linear(0.5))));
        }
        b.frame(&mut a, vec![]);
        built(&b, &mut a);
        // Long enough for the memory watch's readings to settle.
        let start = std::time::Instant::now();
        while start.elapsed().as_secs() < 8 {
            b.frame(&mut a, vec![]);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let used = crate::gpu_memory::sample(&state).map(|s| (s.used >> 20, s.budget >> 20));
        println!(
            "PERF memory/falloff_{on} big_mesh_mib={:?} boxes={} used_and_budget_mib={used:?}",
            (a.viewport_gpu.as_ref().unwrap())
                .mesh_bytes(id)
                .map(|bytes| bytes >> 20),
            a.gpu_memory.stand_ins.len(),
        );
    }
}
