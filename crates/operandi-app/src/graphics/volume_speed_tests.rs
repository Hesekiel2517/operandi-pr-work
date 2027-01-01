//! Timing only, never merged: big smoke in the Advanced view, before and
//! after Use Scene Lights (#2543). Prints SMOKE lines.
use crate::*;
use operandi_core::camera_light::{LightKind, LightSettings};
use operandi_core::channels::{self, Target};
use operandi_core::item_list::AddItemKind;
use operandi_core::vdb_write::{DenseGrid, write_vdb};
use std::time::Instant;

const N: u32 = 256;

/// A lumpy ball of smoke; `phase` moves the lumps.
fn write(path: &std::path::Path, phase: f32) {
    let c = N as f32 * 0.5;
    let mut v = Vec::with_capacity((N * N * N) as usize);
    for z in 0..N {
        for y in 0..N {
            for x in 0..N {
                let p = [x, y, z].map(|a| (a as f32 + 0.5 - c) / c);
                let d = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
                let lumps =
                    (p[0] * 9.0 + phase).sin() * (p[1] * 11.0).sin() * (p[2] * 7.0 + phase).cos();
                v.push(((0.95 - d) * 2.0 + 0.8 * lumps).clamp(0.0, 1.0) * f32::from(d < 0.98));
            }
        }
    }
    let grid = DenseGrid {
        name: "density",
        dims: [N; 3],
        values: &v,
        background: 0.0,
    };
    let size = 2.0 / f64::from(N);
    write_vdb(path, DVec3::splat(-1.0), size, &[grid], 0.0).unwrap();
}

#[test]
#[ignore = "a timing run on a real graphics card"]
fn smoke_speed() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("SMOKE no graphics device");
        return;
    };
    let device = state.device.clone();
    println!("SMOKE adapter {:?}", state.adapter.get_info().name);
    let dir = std::env::temp_dir().join(format!("operandi-smoke-speed-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let files: Vec<String> = (0..4)
        .map(|i| {
            let path = dir.join(format!("smoke{i}.vdb"));
            write(&path, i as f32 * 0.4);
            path.to_string_lossy().into_owned()
        })
        .collect();
    let ctx = Context::default();
    theme::install(&ctx);
    ctx.data_mut(|d| d.insert_temp(Id::new("simulation-scale"), 2.0f32));
    let mut app = Operandi::empty();
    app.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    app.run(Command::NewMesh);
    app.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::new(4.0, 0.05, 4.0))
            .unwrap()
            .into();
    app.editor
        .scene
        .active_mut()
        .unwrap()
        .transform
        .translation
        .y = -1.2;
    app.run(Command::AddItem(AddItemKind::Volume));
    let id = app.editor.scene.selection.item.unwrap();
    // All four are read before any timing.
    for f in files.iter().rev() {
        channels::set(&mut app.editor, Target::Item(id), "vdbFile", f).unwrap();
        let v = app.editor.scene.item(id).unwrap().volume.clone().unwrap();
        let state = app.volumes.get_blocking(&v.source_key());
        assert!(
            matches!(state, Some(crate::volume_cache::VolumeState::Ready(_))),
            "{f}"
        );
    }
    app.editor.scene.select_item(None);
    app.display.settings.active.style = view_display::Style::Advanced;
    app.display.settings.inactive.style = view_display::Style::Advanced;
    app.execute("operandi.view3d.advancedLighting Scene");
    app.execute("view3d.showGnzShadows true");
    app.camera.view = crate::camera::View::Perspective;
    app.camera.target = DVec3::ZERO;
    app.camera.distance = 4.;
    let mut lights: Vec<u64> = Vec::new();
    let places = [
        DVec3::new(2.0, 2.0, 1.0),
        DVec3::new(-2.0, 2.5, 1.0),
        DVec3::new(0.0, 2.0, -2.5),
        DVec3::new(1.0, 3.0, 2.0),
    ];
    let mut add = |app: &mut Operandi, n: usize| {
        while lights.len() < n {
            let light = LightSettings {
                intensity: 1.5,
                ..LightSettings::new(LightKind::Point)
            };
            let at = operandi_core::Transform {
                translation: places[lights.len()],
                ..Default::default()
            };
            lights.push(app.editor.scene.add_light(light, at).unwrap());
        }
        app.editor.scene.select_item(None);
        lights[0]
    };
    let frame = |a: &mut Operandi| {
        std::hint::black_box(crate::tests::draw(a, &ctx, vec2(1440., 900.), vec![]));
        let _ = device.poll(egui_wgpu::wgpu::PollType::wait_indefinitely());
    };
    let time = |a: &mut Operandi, name: &str, step: &mut dyn FnMut(&mut Operandi, usize)| {
        for i in 0..8 {
            step(a, i);
            frame(a);
        }
        let mut ms: Vec<f64> = (0..60)
            .map(|i| {
                step(a, i);
                let start = Instant::now();
                frame(a);
                start.elapsed().as_secs_f64() * 1000.
            })
            .collect();
        ms.sort_by(f64::total_cmp);
        println!(
            "SMOKE {name} median={:.2} p95={:.2} max={:.2}",
            ms[30], ms[57], ms[59]
        );
    };
    let sources: Vec<_> = files.clone();
    let mut play = |a: &mut Operandi, i: usize| {
        let f = &sources[i % 4];
        // The first file may be the one already shown.
        if let Err(why) = channels::set(&mut a.editor, Target::Item(id), "vdbFile", f) {
            assert!(why.contains("already"), "{why}");
        }
    };
    let orbit = &mut |a: &mut Operandi, _: usize| a.camera.yaw += 0.01;
    for count in [1, 4] {
        let first = add(&mut app, count);
        let drag = &mut |a: &mut Operandi, i: usize| {
            let at = &mut a.editor.scene.item_mut(first).unwrap().transform;
            at.translation.x = 2.0 + 0.01 * i as f64;
        };
        time(&mut app, &format!("off_{count}_lights_orbit"), orbit);
        time(&mut app, &format!("off_{count}_lights_drag"), drag);
        time(&mut app, &format!("off_{count}_lights_play"), &mut play);
        let on = channels::set(&mut app.editor, Target::Item(id), "vdbSceneLights", "true");
        if on.is_ok() {
            time(&mut app, &format!("on_{count}_lights_orbit"), orbit);
            time(&mut app, &format!("on_{count}_lights_drag"), drag);
            time(&mut app, &format!("on_{count}_lights_play"), &mut play);
            channels::set(&mut app.editor, Target::Item(id), "vdbSceneLights", "false").unwrap();
        }
    }
    let ([w, h], rgba) = app
        .viewport_gpu
        .as_ref()
        .unwrap()
        .read_view(app.active_view)
        .unwrap();
    let mid = ((h / 2 * w + w / 2) * 4) as usize;
    println!("SMOKE view {w}x{h}, middle {:?}", &rgba[mid..mid + 4]);
    let _ = std::fs::remove_dir_all(&dir);
}
