//! Give a final Cycles render the card, then return through the same
//! measured admission policy as ordinary memory stand-ins.
use super::*;

fn needs_card(peak: u64, held: u64, sample: Sample) -> bool {
    sample.budget != 0
        && sample.used.max(peak.saturating_add(held)) as f64 > HIGH * sample.budget as f64
}

fn render_probe_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("OPERANDI_RENDER_CARD_PROBE").is_some())
}

impl Operandi {
    pub(crate) fn sync_render_card(&mut self) {
        let request = self
            .render
            .card_requests
            .as_ref()
            .and_then(|rx| rx.try_recv().ok());
        if let Some(request) = &request {
            let shared = self
                .viewport_gpu
                .as_ref()
                .is_some_and(|gpu| gpu.matches_render_device(request));
            self.render.may_use_card = shared;
            self.render.shared_card_peak = shared.then_some(request.estimated_peak);
            if shared && let Some(gpu) = &self.viewport_gpu {
                self.gpu_memory.last = sample(&gpu.state).map(|s| {
                    capped(
                        s,
                        pretend_budget(std::env::var(BUDGET_ENV).ok().as_deref()),
                        self.viewport_preferences.limit_card_memory_gb,
                    )
                });
                self.gpu_memory.own = Some(gpu.held_bytes());
            }
        }
        self.apply_render_pressure();
        self.sample_render_probe();
        // Dropping the request releases the worker after any copies and queue drain.
    }

    /// Optional live readings, including frames where the normal watch is frozen.
    pub(crate) fn log_render_card(&self, phase: &str) {
        if !render_probe_enabled() {
            return;
        }
        if let Some(gpu) = &self.viewport_gpu
            && let Some(reading) = sample(&gpu.state)
        {
            let reading = capped(
                reading,
                pretend_budget(std::env::var(BUDGET_ENV).ok().as_deref()),
                self.viewport_preferences.limit_card_memory_gb,
            );
            crate::log_ring::log_line!(
                "Render card ({:?}) {phase}: {} MiB used / {} MiB budget, {} MiB mesh lists, {} boxed, frozen {}, result window open {}",
                gpu.state.adapter.get_info().backend,
                reading.used >> 20,
                reading.budget >> 20,
                gpu.held_bytes() >> 20,
                self.gpu_memory.stand_ins.len(),
                self.gpu_memory.frozen,
                self.render.open
            );
        }
    }

    fn sample_render_probe(&mut self) {
        if !render_probe_enabled() {
            return;
        }
        if self.render.busy() {
            let now = Instant::now();
            if self
                .gpu_memory
                .last_probe
                .is_none_or(|last| now.duration_since(last) >= EVERY)
            {
                self.log_render_card("during final render");
                self.gpu_memory.last_probe = Some(now);
            }
        } else if self.gpu_memory.last_probe.take().is_some() {
            self.log_render_card("after final render");
        }
    }

    fn apply_render_pressure(&mut self) {
        if !self.render.busy() {
            self.render.shared_card_peak = None;
        }
        match self.render.shared_card_peak {
            None if self.gpu_memory.frozen => self.resume_render_views(),
            Some(peak) if !self.gpu_memory.frozen => {
                if let Some(sample) = self.gpu_memory.last
                    && needs_card(peak, self.gpu_memory.own.unwrap_or(0), sample)
                {
                    self.pause_render_views(sample);
                }
            }
            _ => {}
        }
    }

    fn pause_render_views(&mut self, reading: Sample) {
        if let Some(gpu) = self.viewport_gpu.as_mut() {
            for item in &self.editor.scene.items {
                if let Some(bytes) = gpu.mesh_bytes(item.id) {
                    self.gpu_memory
                        .prices
                        .insert(item.id, (item.mesh.cache_id(), bytes));
                }
            }
            gpu.freeze_views();
        }
        self.end_gesture();
        self.drop_drag = None;
        self.resident_cache.forget_card_geometry();
        let watch = &mut self.gpu_memory;
        watch.before_render = self
            .editor
            .scene
            .items
            .iter()
            .filter(|i| i.mesh.polygon_count() > 0)
            .map(|i| (i.id, i.mesh.stamp()))
            .collect();
        watch.frozen = true;
        watch.last = Some(reading);
        watch.own = Some(0);
        watch.render_owns_memory(true, reading, Instant::now());
        watch.back.clear();
        watch.returned = None;
    }

    fn resume_render_views(&mut self) {
        if let Some(gpu) = &mut self.viewport_gpu {
            gpu.release_stills();
        }
        let evaluated = self.memory_display();
        let items = self.triangles_in(evaluated.as_ref().unwrap_or(&self.editor.scene));
        let watch = &mut self.gpu_memory;
        let before = std::mem::take(&mut watch.before_render);
        watch.edited_during_render = self
            .editor
            .scene
            .items
            .iter()
            .filter(|i| i.mesh.polygon_count() > 0 && before.get(&i.id) != Some(&i.mesh.stamp()))
            .map(|i| i.id)
            .collect();
        watch.frozen = false;
        watch.priority_swap = PrioritySwap::Idle;
        // The freeze-start reading can be minutes old and lower than the
        // result window alone. Start the settle interval at the first fresh
        // reading, then extend it as the driver reports staged releases.
        watch.render_pressure = Some((u64::MAX, Instant::now()));
        watch.returning_after_render = true;
        watch
            .stand_ins
            .extend(items.iter().filter(|i| i.1 > 0).map(|i| i.0));
        watch.restoring.clear();
        watch.visibility.clear();
        watch.asked = None;
        // Time spent displaying the still is not a slow draw for Fill to budget against.
        watch.fill.began = None;
        watch.fill.pending = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{box_app, draw, pointer};
    use eframe::egui::{Context, Event, Modifiers, vec2};

    const GIB: u64 = 1 << 30;

    #[test]
    fn freeze_requires_a_peak_or_reading_over_the_box_mark() {
        for budget in [8 * GIB, 12 * GIB] {
            let mark = budget * 85 / 100;
            let held = budget / 4;
            let reading = Sample { used: held, budget };
            assert!(!needs_card(mark - held, held, reading));
            assert!(needs_card(mark - held + 1, held, reading));
            assert!(needs_card(
                0,
                held,
                Sample {
                    used: mark + 1,
                    budget
                }
            ));
            assert!(!needs_card(
                u64::MAX,
                held,
                Sample {
                    used: held,
                    budget: 0
                }
            ));
        }
    }

    #[test]
    fn frozen_input_keeps_navigation_and_numeric_undo() {
        let mut app = box_app();
        app.camera.view = crate::camera::View::Perspective;
        app.editor.scene.selection.faces = vec![5].into();
        app.activate(crate::Tool::Move);
        let ctx = Context::default();
        let size = vec2(1280., 800.);
        draw(&mut app, &ctx, size, vec![]);
        let scene = app.editor.scene.clone();
        let undo = app.editor.history.undo.len();
        let camera = app.camera.clone();
        let start = app
            .handles(app.viewport_rect)
            .first()
            .map(|h| h.2)
            .unwrap_or(app.viewport_rect.center());
        let end = start + vec2(40., 30.);
        app.pause_render_views(Sample {
            used: 11 * GIB,
            budget: 12 * GIB,
        });
        let drag = |app: &mut Operandi, mods| {
            draw(
                app,
                &ctx,
                size,
                vec![
                    pointer(start, true, mods),
                    Event::PointerMoved(end),
                    pointer(end, false, mods),
                ],
            );
        };
        drag(&mut app, Modifiers::NONE);
        assert_eq!(app.editor.scene, scene);
        assert_eq!(app.editor.history.undo.len(), undo);
        assert_eq!(app.camera, camera);
        drag(&mut app, Modifiers::ALT);
        assert_ne!(app.camera, camera);
        let orbited = app.camera.clone();
        drag(&mut app, Modifiers::ALT | Modifiers::SHIFT);
        assert_ne!(app.camera.target, orbited.target);
        let distance = app.camera.distance;
        drag(&mut app, Modifiers::ALT | Modifiers::CTRL);
        assert_ne!(app.camera.distance, distance);
        let resumed = app.camera.clone();

        let mut values = app.editor.session.live.as_ref().unwrap().params.clone();
        values.delta.x = 0.5;
        app.run(crate::Command::Preview(values));
        app.run(crate::Command::Drop);
        assert_ne!(
            app.editor.scene.active().unwrap().mesh,
            scene.active().unwrap().mesh
        );
        app.run(crate::Command::Undo);
        assert_eq!(
            app.editor.scene.active().unwrap().mesh,
            scene.active().unwrap().mesh
        );
        app.run(crate::Command::Redo);
        app.resume_render_views();
        assert!(
            app.gpu_memory
                .edited_during_render
                .contains(&app.editor.scene.active().unwrap().id)
        );
        draw(&mut app, &ctx, size, vec![]);
        assert_eq!(app.camera, resumed);
        assert_ne!(
            app.editor.scene.active().unwrap().mesh,
            scene.active().unwrap().mesh
        );
    }

    #[test]
    fn freeze_copies_each_view_and_releases_the_mesh_buffers() {
        let Some(state) = crate::performance_tests::headless_gpu() else {
            println!("freeze texture and held-byte measurement skipped: no graphics adapter");
            return;
        };
        let mut app = box_app();
        app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
        app.editor.scene.active_mut().unwrap().mesh =
            crate::graphics::shared_geometry_tests::wavy_grid(64).into();
        let ctx = Context::default();
        let frame = |app: &mut Operandi| draw(app, &ctx, vec2(1100., 750.), vec![]);
        frame(&mut app);
        app.split_view();
        app.camera.view = crate::camera::View::Perspective;
        frame(&mut app);
        let gpu = app.viewport_gpu.as_ref().unwrap();
        let before = gpu.read_views();
        assert_eq!(before.len(), 2);
        let held = gpu.held_bytes();
        assert!(held > 0);
        let now = Instant::now();
        app.pause_render_views(Sample {
            used: 11 * GIB,
            budget: 12 * GIB,
        });
        let time = now.elapsed();
        app.camera.yaw += 0.8;
        frame(&mut app);
        let gpu = app.viewport_gpu.as_ref().unwrap();
        assert_eq!(gpu.held_bytes(), 0);
        assert_eq!(gpu.read_views(), before);
        app.resume_render_views();
        // The first resumed draw can still contain stand-ins while the
        // driver's render allocation settles. Drive the ordinary Fill queue.
        let deadline = Instant::now() + Duration::from_secs(12);
        loop {
            frame(&mut app);
            if app.viewport_gpu.as_ref().unwrap().held_bytes() > 0 {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "mesh never returned through Fill"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        let gpu = app.viewport_gpu.as_ref().unwrap();
        assert!(gpu.held_bytes() > 0);
        assert_ne!(gpu.read_views(), before);
        println!(
            "generated 4096 quads, 2 views, 12 GiB budget: {held} mesh bytes -> 0 -> {}, freeze {:?}",
            gpu.held_bytes(),
            time
        );
    }

    #[test]
    fn long_freeze_waits_for_fresh_readings_after_the_session_ends() {
        let mut app = box_app();
        let mut sample = Sample {
            used: GIB / 4,
            budget: 3 * GIB,
        };
        app.pause_render_views(sample);
        app.resume_render_views();
        let items = app.item_triangles();
        let watch = &mut app.gpu_memory;
        let boxed = watch.stand_ins.clone();
        assert!(!boxed.is_empty());
        let end = Instant::now() + Duration::from_secs(60);
        sample.used = GIB;
        watch.plan_at(sample, &items, &BTreeSet::new(), end);
        assert_eq!(watch.stand_ins, boxed);
        sample.used -= GIB / 4;
        watch.plan_at(sample, &items, &BTreeSet::new(), end + EVERY);
        watch.plan_at(sample, &items, &BTreeSet::new(), end + SETTLE);
        assert_eq!(watch.stand_ins, boxed, "driver freed another batch late");
        watch.plan_at(sample, &items, &BTreeSet::new(), end + EVERY + SETTLE);
        assert!(watch.stand_ins.is_empty());
    }

    /// Replay a driver which retains its heap pages after mesh lists are freed.
    /// Only the samples and allocation sizes are synthetic. Freeze and resume
    /// enumerate the same generated scene as the viewport.
    #[test]
    fn flat_post_render_reading_does_not_keep_boxing_meshes() {
        const MIB: u64 = 1 << 20;
        const LIST: u64 = 5 * MIB;
        const BASE: u64 = 1824 * MIB;
        const COUNT: usize = 120;
        use crate::render_ui::{RenderOverrides, tests as render_tests};
        let (mut app, ctx, folder) = render_tests::app("flat-card-reading");
        let grid = crate::graphics::shared_geometry_tests::wavy_grid(80);
        let mesh = operandi_core::MeshSlot::from(grid);
        app.editor.scene.active_mut().unwrap().mesh = mesh.clone();
        for _ in 1..COUNT {
            app.editor.scene.new_mesh().unwrap();
            app.editor.scene.active_mut().unwrap().mesh = mesh.clone();
        }
        let reading = |used| {
            capped(
                Sample {
                    used,
                    budget: 12 * GIB,
                },
                None,
                3,
            )
        };
        let mut items = app.item_triangles();
        items.retain(|i| i.1 > 0);
        assert_eq!(items.len(), COUNT);
        let total_triangles: u64 = items.iter().map(|i| i.1).sum();
        let keep = BTreeSet::new();
        app.gpu_memory.with_the_apps_waits();
        let full = COUNT as u64 * LIST;
        let start = Instant::now();
        let before = reading(BASE + full);
        for item in &mut items {
            item.2 = true;
            app.gpu_memory
                .prices
                .insert(item.0, (mesh.cache_id(), LIST));
        }
        app.gpu_memory.own = Some(full);
        app.gpu_memory
            .plan_reading(before, &items, &keep, false, start);
        assert!(app.gpu_memory.stand_ins.is_empty());
        app.render.overrides = Some(RenderOverrides {
            size: Some([16, 16]),
            samples: Some(100), // the fake renderer waits for finish()
            path: Some(folder.join("grid.png")),
            ..Default::default()
        });
        app.start_render(&ctx);
        assert!(app.render.busy() && app.render.open);
        app.render.shared_card_peak = Some(0); // same device, live pressure triggers the freeze
        let during = reading(3500 * MIB);
        app.gpu_memory.last = Some(during);
        app.sync_render_card();
        assert!(app.gpu_memory.frozen);
        assert_eq!(app.gpu_memory.own, Some(0));
        app.render.control().unwrap().finish();
        render_tests::wait(&mut app, &ctx);
        app.sync_render_card();
        assert!(app.render.last.as_ref().unwrap().is_ok() && app.render.open);
        assert!(app.render.shared_card_peak.is_none());
        assert!(!app.gpu_memory.frozen);
        let held_bytes = |watch: &MemoryWatch| (COUNT - watch.stand_ins.len()) as u64 * LIST;
        let mut frame = |app: &mut Operandi, used, tick| {
            let watch = &mut app.gpu_memory;
            for item in &mut items {
                item.2 = !watch.stand_ins.contains(&item.0);
                if item.2 {
                    watch.restoring.remove(&item.0);
                }
            }
            watch.own = Some(held_bytes(watch));
            watch.plan_reading(
                reading(used),
                &items,
                &keep,
                app.render.may_be_using_card(),
                start + EVERY * tick,
            );
        };
        // The first returns fit. Remaining render/view allocations then
        // leave the driver at the reported 2.5 GiB for a long time.
        for tick in 1..=16 {
            let used = 2048 * MIB + held_bytes(&app.gpu_memory);
            frame(&mut app, used, tick);
        }
        let initial = app.gpu_memory.stand_ins.clone();
        assert!((1..COUNT).contains(&initial.len()));
        for &id in app.gpu_memory.prices.keys() {
            app.gpu_memory.visibility.observe(
                id,
                if initial.contains(&id) {
                    Class::Visible
                } else {
                    Class::Outside
                },
            );
        }
        let initial_held = held_bytes(&app.gpu_memory);
        for tick in 17..=216 {
            frame(&mut app, 2560 * MIB, tick);
            assert_eq!(
                app.gpu_memory.stand_ins, initial,
                "flat reading at tick {tick}"
            );
        }
        println!(
            "generated {total_triangles} triangles; 3072 MiB limit; before {} MiB, frozen {} MiB, result open 2560 MiB for 200 readings; boxes {} -> {}, held {} -> {} MiB",
            before.used / MIB,
            during.used / MIB,
            initial.len(),
            app.gpu_memory.stand_ins.len(),
            initial_held / MIB,
            held_bytes(&app.gpu_memory) / MIB
        );
        app.close_render_window();
        assert!(!app.render.open);
        for tick in 217..=416 {
            // The driver keeps the result pages for another four samples.
            if tick < 221 {
                frame(&mut app, 2560 * MIB, tick);
                assert_eq!(app.gpu_memory.stand_ins, initial);
                continue;
            }
            let previous = app.gpu_memory.stand_ins.clone();
            let used = BASE + held_bytes(&app.gpu_memory);
            frame(&mut app, used, tick);
            assert!(app.gpu_memory.stand_ins.is_subset(&previous));
            assert!(
                (BASE + held_bytes(&app.gpu_memory)) as f64
                    <= MEASURED_RETURN * before.budget as f64
            );
        }
        let held = held_bytes(&app.gpu_memory);
        assert!(app.gpu_memory.stand_ins.is_empty());
        println!(
            "result closed, {} MiB used, {} MiB held, 0 boxed",
            (BASE + held) / MIB,
            held / MIB
        );
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn return_after_freeze_admits_visible_before_offscreen_in_scene_order() {
        for budget in [8 * GIB, 12 * GIB] {
            let mut watch = MemoryWatch {
                stand_ins: BTreeSet::from([1, 2, 3, 4]),
                edited_during_render: BTreeSet::from([4]),
                returning_after_render: true,
                own: Some(0),
                ..Default::default()
            };
            let keep = BTreeSet::from([3]); // currently edited, even if offscreen
            watch.visibility.observe(1, Class::Outside);
            watch.visibility.observe(2, Class::Visible);
            watch.visibility.observe(4, Class::Outside);
            let start = Instant::now();
            let sample = Sample { used: GIB, budget };
            watch.plan_at(
                sample,
                &[
                    (1, 10_000, false),
                    (2, 20_000, false),
                    (3, 10_000, false),
                    (4, 10_000, false),
                ],
                &keep,
                start,
            );
            assert_eq!(watch.stand_ins, BTreeSet::from([1]));
            watch.plan_at(
                sample,
                &[
                    (1, 10_000, false),
                    (2, 20_000, true),
                    (3, 10_000, true),
                    (4, 10_000, true),
                ],
                &keep,
                start + EVERY,
            );
            assert!(watch.stand_ins.is_empty());
        }
    }
}
