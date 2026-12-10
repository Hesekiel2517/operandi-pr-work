//! Give a final Cycles render the card, then return through the same
//! measured admission policy as ordinary memory stand-ins.
use super::*;

/// Before the worker allocates, reserve the part of its peak that doesn't
/// fit. Subsequent readings already include the render's allocations.
fn render_shortfall(peak: u64, sample: Sample, starting: bool) -> u64 {
    if sample.budget == 0 {
        return 0;
    }
    let ceiling = (HIGH * sample.budget as f64) as u64;
    if starting {
        peak.saturating_sub(ceiling.saturating_sub(sample.used))
    } else {
        sample.used.saturating_sub(ceiling).min(peak)
    }
}

impl MemoryWatch {
    /// Stop at the first whole mesh that covers the remaining reservation.
    fn release_for_render(
        &mut self,
        donors: Vec<u64>,
        mut needed: u64,
        mut release: impl FnMut(u64) -> u64,
    ) {
        for id in donors {
            if needed == 0 {
                break;
            }
            let bytes = release(id);
            needed = needed.saturating_sub(bytes);
            self.restoring.remove(&id);
            self.stand_ins.insert(id);
        }
    }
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
            if shared && let Some(gpu) = &self.viewport_gpu {
                let reading = read_card(&gpu.state);
                self.gpu_memory.auto_limit_bytes = reading.and_then(Reading::auto_limit);
                self.gpu_memory.last =
                    reading.map(|r| r.effective(self.viewport_preferences.limit_card_memory_gb));
                self.gpu_memory.own = Some(gpu.held_bytes());
            }
            self.render_device_ready(request, shared);
        } else {
            self.apply_render_pressure(false);
        }
        self.sample_render_probe();
        // Dropping the request releases the worker after the evicted buffers retire.
    }

    fn render_device_ready(
        &mut self,
        request: &operandi_cycles::render_card::DeviceRequest,
        shared: bool,
    ) {
        self.render.may_use_card = shared;
        self.render.shared_card_peak = shared.then_some(request.estimated_peak);
        if !shared {
            let reason = match request.gpu.as_deref() {
                None => "CPU keep",
                Some(_) => "GPU keep (no confirmed match to viewport adapter)",
            };
            crate::log_ring::log_line!(
                "Render card start: {reason} ({}), released 0 items",
                request.device_id
            );
        }
        self.apply_render_pressure(true);
    }

    /// Optional live readings, including frames where the normal watch is frozen.
    pub(crate) fn log_render_card(&self, phase: &str) {
        if !render_probe_enabled() {
            return;
        }
        if let Some(gpu) = &self.viewport_gpu
            && let Some(reading) = read_card(&gpu.state)
        {
            let reading = reading.effective(self.viewport_preferences.limit_card_memory_gb);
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

    pub(crate) fn apply_render_pressure(&mut self, starting: bool) {
        if !self.render.busy() {
            self.render.shared_card_peak = None;
        }
        match self.render.shared_card_peak {
            None if self.gpu_memory.frozen => self.resume_render_views(),
            Some(peak) if !self.gpu_memory.frozen => {
                if let Some(mut sample) = self.gpu_memory.last {
                    // Driver counters can lag the last viewport upload.
                    let peel = self.viewport_gpu.as_ref().map_or(0, |gpu| gpu.peel_bytes());
                    sample.used = sample.used.max(self.gpu_memory.own.unwrap_or(0) + peel);
                    let needed = render_shortfall(peak, sample, starting);
                    let released = if needed > 0 {
                        self.pause_render_views(sample, needed)
                    } else {
                        0
                    };
                    if starting || needed > 0 {
                        let phase = if starting { "start" } else { "pressure" };
                        crate::log_ring::log_line!(
                            "Render card {phase}: GPU reserve {} MiB, {} MiB used of {} MiB, {} MiB shortfall at 85%, released {released} items",
                            peak >> 20,
                            sample.used >> 20,
                            sample.budget >> 20,
                            needed >> 20
                        );
                    }
                } else if starting {
                    crate::log_ring::log_line!(
                        "Render card start: GPU reserve {} MiB, no card reading, released 0 items",
                        peak >> 20
                    );
                }
            }
            _ => {}
        }
    }

    fn pause_render_views(&mut self, reading: Sample, needed: u64) -> usize {
        let mut released = 0;
        let edited: BTreeSet<_> = self.edited_for_memory().into_iter().collect();
        if let Some(gpu) = self.viewport_gpu.as_mut() {
            // Optional viewport shading yields before shared mesh lists.
            let optional = gpu.screen_effect_bytes()
                + gpu.screen_reflection_bytes()
                + gpu.shadow_bytes()
                + gpu.peel_bytes()
                + gpu.progressive_aa_bytes();
            let needed = needed.saturating_sub(optional);
            gpu.budget_optional_surfaces(0, true);
            gpu.budget_shadows(0);
            gpu.drop_peel();
            gpu.release_progressive_aa();
            let watch = &mut self.gpu_memory;
            let donors = gpu.render_donors(|id| (edited.contains(&id), watch.visibility.class(id)));
            // Save prices before shared allocations start losing their owners.
            for &id in &donors {
                if let Some(bytes) = gpu.mesh_bytes(id)
                    && let Some(item) = self.editor.scene.item(id)
                {
                    watch.prices.insert(id, (item.mesh.cache_id(), bytes));
                }
            }
            watch.release_for_render(donors, needed, |id| {
                released += 1;
                self.resident_cache.forget(id);
                gpu.release_render_mesh(id)
            });
            watch.own = Some(gpu.held_bytes());
            // Retire in-flight viewport commands before unblocking Cycles.
            let _ = gpu
                .state
                .device
                .poll(egui_wgpu::wgpu::PollType::wait_indefinitely());
        }
        self.end_gesture();
        self.drop_drag = None;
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
        watch.render_owns_memory(true, reading, Instant::now());
        watch.back.clear();
        watch.returned = None;
        released
    }

    fn resume_render_views(&mut self) {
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
        watch.render_pressure = Some(RenderPressure {
            non_mesh: u64::MAX,
            quiet_since: Instant::now(),
            first_idle: None,
        });
        watch.returning_after_render = true;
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
    fn cpu_final_render_preserves_loaded_meshes_and_upload_count() {
        use crate::render_ui::{RenderOverrides, tests as render_tests};
        const MIB: u64 = 1 << 20;
        let (mut app, ctx, folder) = render_tests::app("cpu-render-residency");
        app.force_resident = true;
        app.viewport_gpu =
            crate::performance_tests::headless_gpu().map(crate::gpu::ViewportGpu::new);
        app.render_preferences.render_device = crate::render_preferences::RenderDevice::Cpu;
        let mesh = app.editor.scene.active().unwrap().mesh.clone();
        let boxed = app.editor.scene.active().unwrap().id;
        for _ in 0..5 {
            app.editor.scene.new_mesh().unwrap();
            app.editor.scene.active_mut().unwrap().mesh = mesh.clone();
        }
        // The replay owns the readings for the whole test, including frames
        // drawn after the polling interval has elapsed.
        app.gpu_memory.replaying_readings = true;
        app.viewport_preferences.limit_card_memory_gb = Some(3);
        app.gpu_memory.cap_gb = Some(3);
        let frame = |app: &mut Operandi| draw(app, &ctx, vec2(1000., 700.), vec![]);
        app.gpu_memory.stand_ins.insert(boxed);
        frame(&mut app);
        let resident: Vec<_> = app
            .item_triangles()
            .into_iter()
            .filter(|i| i.1 > 0 && i.2)
            .map(|i| (i.0, app.resident_cache.geometry(i.0).unwrap()))
            .collect();
        assert_eq!(resident.len(), 5);
        let counters = |app: &Operandi| {
            app.viewport_gpu
                .as_ref()
                .map(|g| (g.held_bytes(), g.uploaded_bytes()))
        };
        let before = counters(&app);
        let reading = |used| Sample {
            used: used * MIB,
            budget: 3 * GIB,
        };
        app.gpu_memory.own = Some(1670 * MIB);
        app.gpu_memory.last = Some(reading(2355));
        // The one part that was already boxed cannot fit in the spare room.
        app.gpu_memory.prices.insert(boxed, (mesh.cache_id(), GIB));
        app.render.overrides = Some(RenderOverrides {
            samples: Some(100),
            size: Some([16, 16]),
            path: Some(folder.join("cpu.png")),
            ..Default::default()
        });
        app.start_render(&ctx);
        assert!(app.render.busy() && !app.render.may_be_using_card());
        let check_frame = |app: &mut Operandi, used| {
            app.sync_render_card();
            let items = app.item_triangles();
            let keep = app.edited_for_memory().into_iter().collect();
            let render = RenderBudget::current(&app.render);
            app.gpu_memory
                .plan_reading(reading(used), &items, &keep, render, Instant::now());
            frame(app);
            assert_eq!(app.gpu_memory.stand_ins, BTreeSet::from([boxed]));
            assert_eq!(counters(app), before);
        };
        // Also exercise a transient above the ordinary eviction mark.
        for used in [2355, 2048, 2750, 2048] {
            check_frame(&mut app, used);
        }
        app.render.control().unwrap().finish();
        render_tests::wait(&mut app, &ctx);
        check_frame(&mut app, 2048);
        assert!(!app.gpu_memory.frozen && !app.render.busy());
        assert_eq!(app.gpu_memory.stand_ins, BTreeSet::from([boxed]));
        assert_eq!(counters(&app), before);
        for (id, geometry) in resident {
            assert!(std::sync::Arc::ptr_eq(
                &geometry,
                &app.resident_cache.geometry(id).unwrap()
            ));
        }
        let _ = std::fs::remove_dir_all(folder);
    }

    /// The RX 6800 XT report. Model the driver heaps and list sizes so this
    /// exercises F9 and the budget watch even without a test GPU.
    #[test]
    fn render_start_keeps_all_1856_meshes_with_room_on_an_8_gib_card() {
        use crate::render_preferences::RenderDevice;
        use crate::render_ui::{RenderOverrides, tests as render_tests};
        use operandi_cycles::RenderControl;
        const MIB: u64 = 1 << 20;
        const HELD: u64 = 2421 * MIB;
        let reading = |used| {
            let heap = Heap {
                on_card: true,
                used,
                budget: 16 * GIB,
            };
            capped(card_sample(&[heap], true).unwrap(), None, 8)
        };
        let before = reading(47 * GIB / 10);
        let headroom = (HIGH * before.budget as f64) as u64 - before.used;
        let (mut app, ctx, folder) = render_tests::app("render-start-8gib");
        app.force_resident = true;
        let mesh = app.editor.scene.active().unwrap().mesh.clone();
        for index in 1..1856 {
            app.editor
                .scene
                .new_mesh_named(Some(format!("Part {index}")))
                .unwrap();
            app.editor.scene.active_mut().unwrap().mesh = mesh.clone();
        }
        app.viewport_preferences.limit_card_memory_gb = Some(8);
        draw(&mut app, &ctx, vec2(1000., 700.), vec![]);
        let meshes: Vec<_> = app
            .item_triangles()
            .into_iter()
            .filter(|i| i.1 > 0)
            .map(|(id, _, built)| {
                assert!(built);
                (id, app.resident_cache.geometry(id).unwrap())
            })
            .collect();
        assert_eq!(meshes.len(), 1856);
        for (case, device, name, shared, peak) in [
            ("cpu", RenderDevice::Cpu, None, false, 0),
            (
                "unknown",
                RenderDevice::Automatic,
                Some("Unknown AMD device"),
                false,
                8 * GIB,
            ),
            (
                "gpu",
                RenderDevice::GraphicsCard,
                Some("AMD Radeon RX 6800 XT"),
                true,
                headroom,
            ),
        ] {
            app.render_preferences.render_device = device;
            app.gpu_memory.own = Some(HELD);
            let start = Instant::now();
            let check = |app: &mut Operandi, sample, now| {
                let render = RenderBudget::current(&app.render);
                let items = app.item_triangles();
                app.gpu_memory
                    .plan_reading(sample, &items, &BTreeSet::new(), render, now);
                draw(app, &ctx, vec2(1000., 700.), vec![]);
                for (id, original) in &meshes {
                    assert!(std::sync::Arc::ptr_eq(
                        original,
                        &app.resident_cache.geometry(*id).unwrap()
                    ));
                }
                assert!(
                    app.gpu_memory.stand_ins.is_empty(),
                    "{case}: mesh was boxed"
                );
                assert!(!app.gpu_memory.frozen, "{case}: viewport paused");
                assert_eq!(app.gpu_memory.own, Some(HELD));
            };
            check(&mut app, before, start);
            app.render.overrides = Some(RenderOverrides {
                samples: Some(100),
                size: Some([16, 16]),
                path: Some(folder.join("frame.png")),
                ..Default::default()
            });
            app.render_key();
            assert!(app.render.busy() && app.render.open);
            app.sync_render_card(); // device has not reported yet
            check(&mut app, before, start + EVERY);

            // Deliver the blocking worker notification. Only its physical adapter
            // match is supplied here in place of querying the host test adapter.
            let control = RenderControl::default();
            let (tx, rx) = std::sync::mpsc::channel();
            control.set_card_watch(Some(tx));
            std::thread::scope(|scope| {
                scope.spawn(|| control.report_render_device(name, case, 0, peak));
                let request = rx.recv_timeout(Duration::from_secs(5)).unwrap();
                app.render_device_ready(&request, shared);
            });
            check(&mut app, before, start + EVERY * 2);
            app.render.control().unwrap().finish();
            render_tests::wait(&mut app, &ctx);
            app.sync_render_card();
            assert!(app.render.last.as_ref().unwrap().is_ok());
            check(&mut app, reading(55 * GIB / 10), start + SETTLE);
        }
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn gpu_render_releases_only_the_peak_that_exceeds_headroom() {
        const MIB: u64 = 1 << 20;
        const LIST: u64 = 32 * MIB;
        let reading = Sample {
            used: 2355 * MIB,
            budget: 3 * GIB,
        };
        let headroom = (HIGH * reading.budget as f64) as u64 - reading.used;
        let peak = headroom + 2 * LIST;
        let mut app = box_app();
        app.gpu_memory.stand_ins.insert(8);
        let mut resident: BTreeSet<_> = (1..8).collect();
        let mut reserve = |app: &mut Operandi, peak| {
            app.gpu_memory.release_for_render(
                resident.iter().copied().collect(),
                render_shortfall(peak, reading, true),
                |id| {
                    assert!(resident.remove(&id));
                    LIST
                },
            );
        };
        reserve(&mut app, headroom);
        assert_eq!(app.gpu_memory.stand_ins, BTreeSet::from([8]));
        reserve(&mut app, peak);
        assert_eq!(app.gpu_memory.stand_ins, BTreeSet::from([1, 2, 8]));
        assert_eq!(resident, (3..8).collect());
        app.resume_render_views();
        assert_eq!(app.gpu_memory.stand_ins, BTreeSet::from([1, 2, 8]));
        assert_eq!(
            render_shortfall(peak, reading, false),
            0,
            "no second reservation"
        );
        assert_eq!(
            render_shortfall(
                peak,
                Sample {
                    used: u64::MAX,
                    ..reading
                },
                true
            ),
            peak
        );
        assert_eq!(
            render_shortfall(
                peak,
                Sample {
                    budget: 0,
                    ..reading
                },
                true
            ),
            0
        );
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
        app.pause_render_views(
            Sample {
                used: 11 * GIB,
                budget: 12 * GIB,
            },
            GIB,
        );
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
    fn freeze_keeps_each_view_and_releases_only_the_requested_mesh_bytes() {
        let Some(state) = crate::performance_tests::headless_gpu() else {
            println!("freeze texture and held-byte measurement skipped: no graphics adapter");
            return;
        };
        let mut app = box_app();
        app.viewport_gpu = Some(crate::gpu::ViewportGpu::new(state));
        app.editor.scene.active_mut().unwrap().mesh =
            crate::graphics::shared_geometry_tests::wavy_grid(64).into();
        let donor = app.editor.scene.active().unwrap().id;
        app.editor.scene.new_mesh().unwrap();
        app.editor.scene.active_mut().unwrap().mesh =
            crate::graphics::shared_geometry_tests::wavy_grid(16).into();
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
        let released = gpu.mesh_bytes(donor).unwrap();
        assert!(held > released);
        let uploaded = gpu.uploaded_bytes();
        let reading = Sample {
            used: 2 * GIB,
            budget: 3 * GIB,
        };
        let headroom = (HIGH * reading.budget as f64) as u64 - reading.used;
        app.pause_render_views(
            reading,
            render_shortfall(headroom + released, reading, true),
        );
        app.camera.yaw += 0.8;
        frame(&mut app);
        let gpu = app.viewport_gpu.as_ref().unwrap();
        assert_eq!(gpu.held_bytes(), held - released);
        assert_eq!(gpu.uploaded_bytes(), uploaded);
        assert_eq!(app.gpu_memory.stand_ins, BTreeSet::from([donor]));
        assert_eq!(gpu.read_views(), before);
        app.resume_render_views();
        // The first resumed draw can still contain stand-ins while the
        // driver's render allocation settles. Drive the ordinary Fill queue.
        let deadline = Instant::now() + Duration::from_secs(12);
        loop {
            frame(&mut app);
            if app
                .viewport_gpu
                .as_ref()
                .unwrap()
                .mesh_bytes(donor)
                .is_some()
            {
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
    }

    #[test]
    fn long_freeze_waits_for_fresh_readings_after_the_session_ends() {
        let mut app = box_app();
        let mut sample = Sample {
            used: GIB / 4,
            budget: 3 * GIB,
        };
        app.gpu_memory
            .stand_ins
            .insert(app.editor.scene.active().unwrap().id);
        app.pause_render_views(sample, GIB);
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
            .plan_reading(before, &items, &keep, RenderBudget::Idle, start);
        assert!(app.gpu_memory.stand_ins.is_empty());
        app.render.overrides = Some(RenderOverrides {
            size: Some([16, 16]),
            samples: Some(100), // the fake renderer waits for finish()
            path: Some(folder.join("grid.png")),
            ..Default::default()
        });
        app.start_render(&ctx);
        assert!(app.render.busy() && app.render.open);
        app.render.shared_card_peak = Some(full); // same device, live pressure triggers the freeze
        let during = reading(3500 * MIB);
        app.gpu_memory.last = Some(during);
        app.sync_render_card();
        assert!(app.gpu_memory.frozen);
        // Supply the measured list releases for this driver-only replay.
        app.gpu_memory.release_for_render(
            items.iter().map(|i| i.0).collect(),
            render_shortfall(full, during, false),
            |_| LIST,
        );
        app.gpu_memory.own = Some(full - app.gpu_memory.stand_ins.len() as u64 * LIST);
        app.render.control().unwrap().finish();
        render_tests::wait(&mut app, &ctx);
        app.sync_render_card();
        assert!(app.render.last.as_ref().unwrap().is_ok() && app.render.open);
        assert!(app.render.shared_card_peak.is_none());
        assert!(!app.gpu_memory.frozen);
        let held_bytes = |watch: &MemoryWatch| (COUNT - watch.stand_ins.len()) as u64 * LIST;
        let mut frame = |app: &mut Operandi, used, tick| {
            let render = RenderBudget::current(&app.render);
            let watch = &mut app.gpu_memory;
            for item in &mut items {
                item.2 = !watch.stand_ins.contains(&item.0);
                if item.2 {
                    watch.restoring.remove(&item.0);
                }
            }
            watch.own = Some(held_bytes(watch));
            watch.plan_reading(reading(used), &items, &keep, render, start + EVERY * tick);
        };
        // The first returns fit. Remaining render/view allocations then
        // leave the driver at 2.8 GiB (above the return mark) for a long time.
        for tick in 1..=16 {
            let used = 2400 * MIB + held_bytes(&app.gpu_memory);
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
            frame(&mut app, 2880 * MIB, tick);
            assert_eq!(
                app.gpu_memory.stand_ins, initial,
                "flat reading at tick {tick}"
            );
        }
        println!(
            "generated {total_triangles} triangles; 3072 MiB limit; before {} MiB, frozen {} MiB, result open 2880 MiB for 200 readings; boxes {} -> {}, held {} -> {} MiB",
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
                frame(&mut app, 2880 * MIB, tick);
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
