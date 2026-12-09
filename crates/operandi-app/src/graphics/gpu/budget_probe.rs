//! CPU portions of the over-budget frame and cold restoration, runnable
//! on machines where the test process has no graphics device.
use super::*;
use crate::graphics::budget_visibility::{TILES, View, Visibility};
use crate::graphics::{shared_geometry_tests::wavy_grid, wire_pull};
use std::hint::black_box;
use std::time::Instant;

#[test]
#[ignore = "optimized timing of generated scenes and cold geometry packing"]
fn card_budget_cpu_costs() {
    let mut scene = operandi_core::Scene::default();
    scene.new_mesh().unwrap();
    let mut part = scene.active().unwrap().clone();
    part.mesh = wavy_grid(128).into();
    let camera = crate::gpu_scene::camera_uniform(
        &crate::Camera::default(),
        eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(1440., 900.),
        ),
        false,
    );
    let depth = [0.9; TILES * TILES];
    let views = [View {
        camera: &camera,
        size: [1440, 900],
        depth: Some(&depth),
    }];
    for n in [1, 1850] {
        let mut scene = scene.clone();
        for i in 0..n {
            let mut item = part.clone();
            item.id = (i + 1) as u64;
            item.transform.translation =
                glam::DVec3::new((i % 43) as f64 - 21., (i / 43) as f64 - 21., 0.) * 0.25;
            if i == 0 {
                scene.items[0] = item;
            } else {
                scene.items.push(item);
            }
        }
        let items: Vec<_> = scene.items.iter().map(|i| (i.id, 32768, true)).collect();
        let keep = Default::default();
        let mut v = Visibility::default();
        v.sample(&scene, &items, &keep, &views, &keep);
        let mut times = Vec::new();
        let mut plan_times = Vec::new();
        let mut planner = crate::gpu_memory::MemoryWatch::default();
        let reading = crate::gpu_memory::Sample {
            used: 84 << 20,
            budget: 100 << 20,
        };
        planner.own = Some(reading.used);
        planner
            .stand_ins
            .extend(items.iter().step_by(4).map(|i| i.0));
        for _ in 0..200 {
            let t = Instant::now();
            v.sample(black_box(&scene), &items, &keep, &views, &keep);
            times.push(t.elapsed());
            let t = Instant::now();
            planner.plan(reading, black_box(&items), &keep);
            plan_times.push(t.elapsed());
        }
        plan_times.sort();
        println!(
            "BUDGET planning items={n} median_us={:.2} p95_us={:.2}",
            plan_times[100].as_secs_f64() * 1e6,
            plan_times[190].as_secs_f64() * 1e6
        );
        times.sort();
        println!(
            "BUDGET visibility items={n} median_us={:.2} p95_us={:.2}",
            times[100].as_secs_f64() * 1e6,
            times[190].as_secs_f64() * 1e6
        );
    }

    let mut app = crate::tests::box_app();
    app.force_resident = true;
    let cube = app.editor.scene.active().unwrap().clone();
    for i in 1..1850u64 {
        let mut item = cube.clone();
        item.id = cube.id + i;
        item.transform.translation = glam::DVec3::new((i % 43) as f64, (i / 43) as f64, 0.) * 2.;
        app.editor.scene.items.push(item);
    }
    app.frame(false);
    let ctx = eframe::egui::Context::default();
    crate::theme::install(&ctx);
    let mut frames = Vec::new();
    for _ in 0..61 {
        let start = Instant::now();
        crate::tests::draw(&mut app, &ctx, eframe::egui::vec2(1440., 900.), vec![]);
        frames.push(start.elapsed());
    }
    frames.remove(0);
    frames.sort();
    println!(
        "BUDGET frame items=1850 median_ms={:.3} p95_ms={:.3}",
        frames[30].as_secs_f64() * 1e3,
        frames[57].as_secs_f64() * 1e3
    );

    // The average part of a 47M-triangle, 1,850-item model. Keep the
    // source mesh warm, but drop every drawing list between iterations.
    part.mesh = wavy_grid(113).into();
    let triangles = 2 * part.mesh.polygon_count();
    let mut times = Vec::new();
    let mut bytes = 0;
    for _ in 0..31 {
        let mut cache = crate::gpu_scene::Resident::default();
        cache.begin_items(std::iter::empty(), std::iter::empty(), true);
        let t = Instant::now();
        let (g, ..) = cache.item(
            &part,
            glam::DMat4::IDENTITY,
            None,
            None,
            &Default::default(),
        );
        let fill = fill_bytes_in(slim_fill(&g), &g.fill);
        assert!(!g.strokes.is_empty() && g.edges.is_empty());
        let wire = wire_pull::pack(&g.strokes).unwrap();
        bytes = fill.len()
            + g.indices.len() * size_of::<u32>()
            + wire.points.len()
            + wire.records.len()
            + g.wire
                .as_ref()
                .map_or(0, |w| w.features.len() * wire_pull::RECORD_BYTES);
        black_box((&fill, &wire));
        times.push(t.elapsed());
    }
    times.sort();
    println!(
        "BUDGET cold_part triangles={triangles} packed_bytes={bytes} median_ms={:.3} p95_ms={:.3}",
        times[15].as_secs_f64() * 1e3,
        times[29].as_secs_f64() * 1e3
    );
}
