//! Idle recovery, visibility priorities, and UIC-325.
use super::*;

const GB: u64 = 1 << 30;

#[test]
fn idle_budget_dip_then_recovery_restores_every_mesh() {
    let mut watch = MemoryWatch::default();
    watch.with_the_apps_waits();
    let items: Vec<_> = (0..100).map(|id| (id, 100_000, true)).collect();
    let edited = BTreeSet::from([0]);
    let start = Instant::now();
    let mut boxed = false;
    for tick in 0..=20 {
        if tick > 1 && !watch.waiting() {
            break;
        }
        let resident = (items.len() - watch.stand_ins.len()) as u64;
        let used = resident * 8 * GB / 100;
        watch.own = Some(used);
        let budget = if (1..=5).contains(&tick) {
            5 * GB
        } else {
            10 * GB
        };
        watch.plan_at(
            Sample { used, budget },
            &items,
            &edited,
            start + EVERY * tick,
        );
        boxed |= !watch.stand_ins.is_empty();
        assert!(!watch.stand_ins.contains(&0));
    }
    assert!(boxed);
    assert!(
        watch.stand_ins.is_empty(),
        "an 8 GiB scene already fit a 10 GiB budget"
    );
}

#[test]
fn a_budget_recovery_can_restart_an_entirely_boxed_scene() {
    let mut watch = MemoryWatch {
        own: Some(0),
        last: Some(Sample {
            used: 2 * GB,
            budget: 5 * GB,
        }),
        stand_ins: BTreeSet::from([7]),
        cost: 1000.,
        ..Default::default()
    };
    watch.plan(
        Sample {
            used: 2 * GB,
            budget: 10 * GB,
        },
        &[(7, 10_000_000, false)],
        &BTreeSet::new(),
    );
    assert!(watch.stand_ins.is_empty());
    assert!(watch.restoring.contains(&7));
}

#[test]
fn the_final_admission_after_paint_schedules_the_frame_that_draws_it() {
    let mut w = MemoryWatch {
        stand_ins: BTreeSet::from([2]),
        ..Default::default()
    };
    let items = [(1, 1_000_000), (2, 1_000_000)];
    w.update(
        Sample {
            used: GB,
            budget: 10 * GB,
        },
        &items,
        &BTreeSet::new(),
    );
    assert!(w.stand_ins.is_empty());
    assert!(w.waiting());
    assert_eq!(
        w.note(ItemsOverMemory::DontShow).as_deref(),
        Some("1 item hidden: not enough card memory")
    );
    // A settled egui context has no pointer, animation or other source of frames.
    let mut app = Operandi::empty();
    app.gpu_memory = w;
    let ctx = eframe::egui::Context::default();
    for _ in 0..3 {
        let _ = ctx.run(Default::default(), |_| {});
    }
    let delay = |app: &Operandi| {
        ctx.run(Default::default(), |ctx| app.wake_for_gpu_memory(ctx))
            .viewport_output[&eframe::egui::ViewportId::ROOT]
            .repaint_delay
    };
    assert!(delay(&app) <= EVERY);
    app.gpu_memory.restoring.remove(&2);
    assert!(delay(&app) > EVERY);
}

#[test]
fn idle_repaints_rebuild_geometry_and_clear_both_memory_notes() {
    use crate::tests::{box_app, draw};
    use eframe::egui::{Context, vec2};
    for display in [ItemsOverMemory::ShowAsBoxes, ItemsOverMemory::DontShow] {
        let mut a = box_app();
        a.force_resident = true;
        a.viewport_preferences.items_over_card_memory = display;
        let source = a.editor.scene.active().unwrap().clone();
        let mut ids = vec![source.id];
        for _ in 0..19 {
            a.editor.scene.new_mesh().unwrap();
            let item = a.editor.scene.active_mut().unwrap();
            item.mesh = source.mesh.clone();
            ids.push(item.id);
        }
        let keep = a.edited_for_memory().into_iter().collect();
        let ctx = Context::default();
        crate::theme::install(&ctx);
        let frame = |a: &mut Operandi| draw(a, &ctx, vec2(900., 600.), vec![]);
        frame(&mut a);
        let complete = a.item_triangles();
        assert!(ids.iter().all(|id| a.resident_cache.holds(*id)));
        a.gpu_memory.with_the_apps_waits();
        let start = Instant::now();
        let mut saw_note = false;
        for tick in 0..=20 {
            if tick > 1 && !a.gpu_memory.waiting() {
                break;
            }
            let items = a.item_triangles();
            let built = items.iter().filter(|(_, t, b)| *t > 0 && *b).count() as u64;
            let used = built * 8 * GB / 20;
            let budget = if (1..=5).contains(&tick) {
                5 * GB
            } else {
                10 * GB
            };
            a.gpu_memory.own = Some(used);
            a.gpu_memory
                .plan_at(Sample { used, budget }, &items, &keep, start + EVERY * tick);
            a.wake_for_gpu_memory(&ctx);
            frame(&mut a);
            if let Some(note) = a.gpu_memory.note(display) {
                let action = if display == ItemsOverMemory::DontShow {
                    "hidden"
                } else {
                    "box"
                };
                assert!(note.contains(action) && a.overlay_lines(a.viewport_rect).contains(&note));
                saw_note = true;
            }
        }
        assert!(saw_note);
        assert_eq!(a.gpu_memory.note(display), None);
        assert_eq!(a.item_triangles(), complete);
        for id in ids {
            assert!(
                a.resident_cache
                    .drawn_triangles(a.editor.scene.item(id).unwrap())
                    .is_some_and(|t| t > 0),
                "item {id} still lacks its geometry"
            );
        }
    }
}

#[test]
fn parked_wholly_hidden_geometry_releases_before_visible_meshes() {
    let mut app = crate::tests::box_app();
    let id = app.editor.scene.active().unwrap().id;
    let ctx = eframe::egui::Context::default();
    crate::theme::install(&ctx);
    app.force_resident = true;
    let draw =
        |app: &mut Operandi| crate::tests::draw(app, &ctx, eframe::egui::vec2(900., 600.), vec![]);
    draw(&mut app);
    let item = app.editor.scene.item_mut(id).unwrap();
    let count = item.mesh.polygon_count();
    item.elements.hidden.faces.extend(0..count as u32);
    draw(&mut app);
    assert!(app.resident_cache.parked(id));
    assert!(app.release_hidden_meshes());
    assert!(!app.resident_cache.holds(id));
    assert!(!app.release_hidden_meshes());
}

#[test]
fn inside_out_eviction_and_orbit_return_on_a_full_card() {
    let mut w = MemoryWatch::default();
    let classes = [
        Class::Outside,
        Class::Outside,
        Class::Occluded,
        Class::Tiny,
        Class::Visible,
        Class::Outside,
    ];
    let items = [
        (0, 4, true),
        (1, 34, true),
        (2, 12, true),
        (3, 15, true),
        (4, 30, true),
        (5, 5, true),
    ];
    for (i, c) in classes.into_iter().enumerate() {
        for _ in 0..3 {
            w.visibility.observe(i as u64, c);
        }
    }
    let keep = BTreeSet::from([5]);
    // Each triangle represents one byte. Vary the target to see the
    // eviction order, including the tie between two off-screen parts.
    for (budget, expected) in [
        (112, vec![1]),
        (106, vec![0, 1]),
        (97, vec![0, 1, 2]),
        (84, vec![0, 1, 2, 3]),
    ] {
        w.stand_ins.clear();
        w.letting_go = false;
        w.own = Some(100);
        // Add an external allocation: the driver is over its high mark
        // while the viewport prices the scene from its own 100 bytes.
        w.plan(Sample { used: 110, budget }, &items, &keep);
        assert_eq!(w.stand_ins, expected.into_iter().collect());
    }
    w.stand_ins = BTreeSet::from([4]);
    w.prioritize_promoted(4); // the orbit promoted item 4
    w.own = Some(70);
    let reading = Sample {
        used: 83,
        budget: 100,
    };
    w.plan(reading, &items, &keep);
    assert!(
        w.stand_ins.contains(&4),
        "release hidden donors before admitting the visible part"
    );
    assert!(w.stand_ins.contains(&1));
    let held: u64 = items
        .iter()
        .filter(|i| !w.stand_ins.contains(&i.0))
        .map(|i| i.1)
        .sum();
    w.own = Some(held);
    // The same heap reading can persist even after the donor list is gone.
    // Further observations must wait for the original trade to pay for itself.
    let after_trade = w.stand_ins.clone();
    for _ in 0..20 {
        w.prioritize_promoted(4);
        w.plan(reading, &items, &keep);
        assert_eq!(w.stand_ins, after_trade);
    }
    w.plan(
        Sample {
            used: held + 13,
            budget: 100,
        },
        &items,
        &keep,
    );
    assert!(!w.stand_ins.contains(&4));
}

#[test]
fn heavier_buffers_go_first_within_a_visibility_class() {
    let mut w = MemoryWatch {
        own: Some(100),
        ..Default::default()
    };
    w.prices.insert(1, (0, 80));
    w.prices.insert(2, (0, 20));
    w.plan(
        Sample {
            used: 100,
            budget: 100,
        },
        &[(1, 10, true), (2, 90, true)],
        &BTreeSet::new(),
    );
    assert_eq!(w.stand_ins, BTreeSet::from([1]));
}

#[test]
fn cap_changes_apply_immediately_and_only_reduce_the_driver_budget() {
    let reading = Sample {
        used: 3 * GB,
        budget: 24 * GB,
    };
    assert_eq!(capped(reading, None, 0), reading);
    assert_eq!(
        capped(reading, None, 12),
        Sample {
            used: reading.used,
            budget: 12 * GB
        }
    );
    let over = Sample {
        used: 13 * GB,
        ..reading
    };
    assert_eq!(capped(over, None, 12).used, 13 * GB);
    assert_eq!(capped(reading, Some(6 * GB), 12).budget, 6 * GB);
    assert_eq!(capped(reading, None, 48), reading);
    let mut watch = MemoryWatch::default();
    assert!(watch.due(Some(0)));
    assert!(!watch.due(Some(0)));
    assert!(watch.due(Some(12)));
    assert!(watch.due(Some(0)));
}

#[test]
fn pressure_outside_the_meshes_cannot_evict_visible_geometry() {
    let mut watch = MemoryWatch {
        own: Some(GB),
        ..Default::default()
    };
    let items = [
        (1, 1_000_000, true),
        (2, 1_000_000, true),
        (3, 1_000_000, true),
    ];
    watch.visibility.observe(1, Class::Outside);
    watch.visibility.observe(2, Class::Tiny);
    watch.plan(
        Sample {
            used: 5 * GB,
            budget: 4 * GB,
        },
        &items,
        &BTreeSet::new(),
    );
    assert_eq!(watch.stand_ins, BTreeSet::from([1]));
}

/// Generated equal-sized parts; the driver sees uploads two readings late
/// and charges four more bytes per triangle than the viewport's mesh lists.
#[test]
fn heavy_scene_final_render_releases_in_stages_and_returns_settle() {
    replay_final_render(false);
}

#[test]
fn render_during_uploads_keeps_every_reading_under_high() {
    replay_final_render(true);
}

fn replay_final_render(during_uploads: bool) {
    const COUNT: usize = 1_850;
    const TRIANGLES: u64 = 25_400;
    const LIST: u64 = TRIANGLES * 96;
    const CHARGE: u64 = TRIANGLES * 100;
    const BASE: u64 = GB / 4;

    let mut watch = MemoryWatch::default();
    watch.with_the_apps_waits();
    let start = Instant::now();
    let class = |id: u64| match id {
        0..750 => Class::Outside,
        750..1550 => Class::Occluded,
        1550..1650 => Class::Tiny,
        _ => Class::Visible,
    };
    let mut items: Vec<_> = (0..COUNT as u64).map(|id| (id, TRIANGLES, false)).collect();
    for &(id, _, _) in &items {
        watch.visibility.observe(id, class(id));
    }
    // The same geometry at both limits. At 12 GiB even the first-frame
    // estimate fits, then the raw driver charge is 4.63 GiB fully drawn.
    let keep = BTreeSet::new();
    let driver = Sample {
        used: BASE,
        budget: 48 * GB,
    };
    watch.plan_reading(
        capped(driver, None, 12),
        &items,
        &keep,
        RenderBudget::Idle,
        start,
    );
    assert!(watch.stand_ins.is_empty());
    let full = Sample {
        used: BASE + COUNT as u64 * CHARGE,
        ..driver
    };
    watch.own = Some(COUNT as u64 * LIST);
    let loaded: Vec<_> = items.iter().map(|i| (i.0, i.1, true)).collect();
    watch.plan_reading(
        capped(full, None, 12),
        &loaded,
        &keep,
        RenderBudget::Idle,
        start,
    );
    assert!(watch.stand_ins.is_empty());
    let mut history = [0; 2];
    let mut before_render = 0;
    let mut after_render = 0;
    let mut last_change = 0;
    let mut max_return_used = 0;
    for tick in 0..240 {
        let active = (80..100).contains(&tick);
        let render_bytes = match tick {
            // If the render starts during the initial upload it takes
            // the available space before the pending meshes are built.
            80..102 if during_uploads => 12 * GB / 5,
            80..84 => GB,
            84..102 => 3 * GB,
            102..106 => 2 * GB,
            106..110 => GB,
            110..114 => GB / 2,
            _ => 0,
        };
        let held = items.iter().filter(|i| i.2).count() as u64;
        watch.own = Some(held * LIST);
        let used = BASE + render_bytes + history[0] * CHARGE;
        history = [history[1], held];
        let before = watch.stand_ins.clone();
        let sample = capped(
            Sample {
                used,
                budget: 48 * GB,
            },
            None,
            4,
        );
        watch.plan_reading(
            sample,
            &items,
            &keep,
            if active {
                RenderBudget::Uncoordinated
            } else {
                RenderBudget::Idle
            },
            start + EVERY * tick,
        );
        if tick == 79 {
            before_render = before.len();
            assert!((1..COUNT).contains(&before_render));
        }
        if active || (100..114).contains(&tick) {
            assert!(
                watch
                    .stand_ins
                    .difference(&before)
                    .all(|&id| class(id) <= Class::Occluded)
            );
            assert!(
                before.is_subset(&watch.stand_ins),
                "premature return at {tick}"
            );
        }
        if tick == 114 {
            after_render = before.len();
            assert!(after_render > before_render);
        }
        if tick >= 114 {
            assert!(
                watch.stand_ins.is_subset(&before),
                "reboxed after release at {tick}"
            );
        }
        if during_uploads || !(80..114).contains(&tick) {
            // Includes delayed readings and the bytes already uploaded.
            let actual = BASE + render_bytes + held * CHARGE;
            max_return_used = max_return_used.max(used.max(actual));
            assert!(
                (used.max(actual) as f64) <= MEASURED_HIGH * sample.budget as f64,
                "tick {tick}"
            );
        }
        if before != watch.stand_ins {
            last_change = tick;
        }
        // At every step a boxed higher-priority part implies all parts
        // below that class are already boxed.
        let first_kept = items
            .iter()
            .filter(|i| !watch.stand_ins.contains(&i.0))
            .map(|i| class(i.0))
            .min()
            .unwrap();
        assert!(watch.stand_ins.iter().all(|&id| class(id) <= first_kept));
        for (id, _, built) in &mut items {
            let waiting_for_upload = during_uploads && tick < 80 && class(*id) <= Class::Occluded;
            *built = !waiting_for_upload && !watch.stand_ins.contains(id);
            if *built {
                watch.prices.insert(*id, (0, LIST));
                watch.restoring.remove(id);
            }
        }
    }
    let final_held = (COUNT - watch.stand_ins.len()) as u64;
    let used = BASE + final_held * CHARGE;
    assert!(watch.stand_ins.len() < after_render);
    assert!(
        (used + LIST) as f64 > MEASURED_RETURN * (4 * GB) as f64,
        "room remains for another mesh"
    );
    assert!(
        last_change <= 174,
        "boxes still changing 15 s after release"
    );
    println!(
        "render during uploads={during_uploads}, generated {} triangles; boxed before/during/after = {before_render}/{after_render}/{}; final bytes {used}, peak outside render {max_return_used}, last change {:.2} s after release",
        COUNT as u64 * TRIANGLES,
        watch.stand_ins.len(),
        (last_change - 114) as f64 * EVERY.as_secs_f64()
    );
}

/// An underestimated mesh cannot oscillate forever as a one-item batch:
/// even after waiting, the last admission must pay its observed charge.
#[test]
fn an_underpriced_measured_return_backs_off_and_waits_for_room() {
    let mut w = MemoryWatch {
        stand_ins: BTreeSet::from([2]),
        ..Default::default()
    };
    w.with_the_apps_waits();
    let start = Instant::now();
    let items = [(1, 400, true), (2, 290, true)];
    w.prices.extend([(1, (0, 400)), (2, (0, 290))]);
    let keep = BTreeSet::from([1]);
    let read = |w: &mut MemoryWatch, sec, used, held, budget| {
        w.own = Some(held);
        w.plan_at(
            Sample { used, budget },
            &items,
            &keep,
            start + Duration::from_secs(sec),
        );
    };
    read(&mut w, 0, 500, 400, 1000);
    assert!(w.stand_ins.is_empty());
    read(&mut w, 1, 988, 690, 1000);
    read(&mut w, 3, 988, 690, 1000);
    assert_eq!(w.stand_ins, BTreeSet::from([2]));
    assert_eq!(w.calm, CALM * 2);
    for second in 4..30 {
        read(&mut w, second, 500, 400, 1000);
        assert!(
            w.stand_ins.contains(&2),
            "overshooting mesh retried at {second}"
        );
    }
    // A different 280-byte mesh still fits the original headroom.
    w.stand_ins.insert(3);
    w.prices.insert(3, (0, 280));
    w.plan_at(
        Sample {
            used: 500,
            budget: 1000,
        },
        &[(1, 400, true), (2, 290, false), (3, 280, false)],
        &keep,
        start + Duration::from_secs(30),
    );
    assert_eq!(w.stand_ins, BTreeSet::from([2]));
    read(&mut w, 31, 500, 400, 1200);
    assert!(w.stand_ins.is_empty());
}

/// Replay the measured return planner on a generated scene. Uploaded bytes
/// reach the driver's counters two samples late. No real VRAM is allocated.
#[test]
fn freeze_return_on_eight_and_twelve_gib_cards_settles_without_reboxing() {
    const PARTS: u64 = 1850;
    const TRIANGLES: u64 = 25_400;
    const MESH: u64 = 96 * TRIANGLES;
    const DRIVER: u64 = 100 * TRIANGLES;
    for budget in [8 * GB, 12 * GB] {
        let mut watch = MemoryWatch {
            returning_after_render: true,
            own: Some(0),
            ..Default::default()
        };
        watch.with_the_apps_waits();
        let start = Instant::now();
        let mut items = (0..PARTS)
            .map(|id| (id, TRIANGLES, false))
            .collect::<Vec<_>>();
        let visible = PARTS / 3;
        for &(id, _, _) in &items {
            watch.stand_ins.insert(id);
            watch.prices.insert(id, (id as usize, MESH));
            watch.visibility.observe(
                id,
                if id < visible {
                    Class::Visible
                } else {
                    Class::Outside
                },
            );
        }
        watch.render_owns_memory(
            true,
            Sample {
                budget,
                used: budget * 9 / 10,
            },
            start,
        );
        let mut delayed = [0; 2];
        let mut first_visible = None;
        let mut complete = None;
        let mut peak = 0;
        for tick in 1..=100 {
            let built = items.iter().filter(|i| i.2).count() as u64;
            watch.own = Some(built * MESH);
            let reading = Sample {
                budget,
                used: GB / 4 + delayed[0] * DRIVER,
            };
            delayed = [delayed[1], built];
            let before = watch.stand_ins.clone();
            watch.plan_at(reading, &items, &Default::default(), start + EVERY * tick);
            assert!(
                watch.stand_ins.is_subset(&before),
                "reboxed after freeze at tick {tick}"
            );
            for item in &mut items {
                item.2 = !watch.stand_ins.contains(&item.0);
            }
            let visible_drawn = items.iter().take(visible as usize).all(|i| i.2);
            if visible_drawn {
                first_visible.get_or_insert(tick);
            }
            if items[visible as usize..].iter().any(|i| i.2) {
                assert!(visible_drawn);
            }
            if watch.stand_ins.is_empty() {
                complete.get_or_insert(tick);
            }
            peak = peak.max(GB / 4 + items.iter().filter(|i| i.2).count() as u64 * DRIVER);
        }
        assert!((peak as f64) < MEASURED_HIGH * budget as f64);
        assert!(first_visible.unwrap() < complete.unwrap());
        println!(
            "freeze replay: {} GiB, {} triangles, {} held mesh bytes -> 0 -> {}, visible at {:?}, complete at {:?}, peak driver bytes {peak}, zero reboxings",
            budget / GB,
            PARTS * TRIANGLES,
            PARTS * MESH,
            watch.own.unwrap(),
            EVERY * first_visible.unwrap(),
            EVERY * complete.unwrap()
        );
    }
}

#[test]
fn pending_uploads_can_wait_without_evicting_a_resident_mesh() {
    let mut watch = MemoryWatch::default();
    let items = [(1, 4_000_000, true), (2, 1_000_000, false)];
    watch.own = Some(512 << 20);
    watch.visibility.observe(1, Class::Outside);
    let reading = Sample {
        used: 5 * GB / 2,
        budget: 3 * GB,
    };
    watch.plan(reading, &items, &BTreeSet::new());
    assert_eq!(watch.stand_ins, BTreeSet::from([2]));
}

/// Vulkan reports device-local heaps separately from host-visible system memory.
fn vulkan_reading(used: u64, cap_gb: u32) -> Sample {
    let heaps = [
        Heap {
            on_card: true,
            used,
            budget: 12 * GB,
        },
        Heap {
            on_card: false,
            used: 8 * GB,
            budget: 16 * GB,
        },
    ];
    capped(card_sample(&heaps, true).unwrap(), None, cap_gb)
}

#[test]
fn vulkan_idle_after_cpu_render_draws_the_boxed_mesh_with_result_open() {
    replay_cpu_render(96 << 20, false);
}

#[test]
fn vulkan_raising_limit_after_cpu_render_draws_the_mesh_on_the_next_frame() {
    replay_cpu_render(GB, true);
}

fn replay_cpu_render(price: u64, raise_limit: bool) {
    use crate::render_ui::{RenderOverrides, tests as render_tests};
    use eframe::egui::vec2;
    let (mut app, ctx, folder) = render_tests::app(&format!("idle-vulkan-restore-{price}"));
    app.force_resident = true;
    let source = app.editor.scene.active().unwrap().clone();
    app.editor.scene.new_mesh().unwrap();
    app.editor.scene.active_mut().unwrap().mesh = source.mesh.clone();
    let id = source.id;
    app.gpu_memory.with_the_apps_waits();
    app.gpu_memory.stand_ins.insert(id);
    app.gpu_memory
        .prices
        .insert(id, (source.mesh.cache_id(), price));
    app.viewport_preferences.limit_card_memory_gb = Some(3);
    let frame = |app: &mut Operandi| crate::tests::draw(app, &ctx, vec2(900., 600.), vec![]);
    frame(&mut app);
    assert!(!app.resident_cache.holds(id));
    app.render_preferences.render_device = crate::render_preferences::RenderDevice::Cpu;
    app.render.overrides = Some(RenderOverrides {
        samples: Some(100),
        size: Some([16, 16]),
        path: Some(folder.join("result.png")),
        ..Default::default()
    });
    app.start_render(&ctx);
    let read = |app: &mut Operandi, now, used| {
        app.sync_render_card();
        let items = app.item_triangles();
        let keep = app.edited_for_memory().into_iter().collect();
        app.gpu_memory.own = Some(342 << 20);
        app.gpu_memory.plan_reading(
            vulkan_reading(used, app.viewport_preferences.limit_card_memory_gb.unwrap()),
            &items,
            &keep,
            RenderBudget::current(&app.render),
            now,
        );
    };
    let start = Instant::now();
    read(&mut app, start, 2458 << 20);
    assert!(app.render.busy() && app.gpu_memory.stand_ins.contains(&id));
    app.render.control().unwrap().finish();
    render_tests::wait(&mut app, &ctx);
    assert!(app.render.open && !app.render.busy());
    let ticks = if raise_limit {
        assert!(app.gpu_memory.due(Some(3)));
        read(&mut app, start + EVERY, 2458 << 20);
        frame(&mut app);
        assert!(app.gpu_memory.stand_ins.contains(&id));
        app.viewport_preferences.limit_card_memory_gb = Some(8);
        assert!(
            app.gpu_memory
                .due(app.viewport_preferences.limit_card_memory_gb)
        );
        2..=2
    } else {
        1..=16
    };
    for tick in ticks {
        if app.resident_cache.holds(id) {
            break;
        }
        let delay = ctx
            .run(Default::default(), |ctx| app.wake_for_gpu_memory(ctx))
            .viewport_output[&eframe::egui::ViewportId::ROOT]
            .repaint_delay;
        assert!(delay <= EVERY);
        read(&mut app, start + tick * EVERY, 2458 << 20);
        frame(&mut app);
    }
    assert!(
        app.resident_cache.holds(id),
        "idle viewport never rebuilt the box"
    );
    assert!(app.gpu_memory.note(ItemsOverMemory::ShowAsBoxes).is_none());
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn vulkan_raising_limit_restores_visible_mesh_with_an_unbuilt_batch_member() {
    let mut watch = MemoryWatch {
        own: Some(342 << 20),
        stand_ins: BTreeSet::from([1, 2]),
        ..Default::default()
    };
    watch.with_the_apps_waits();
    let items = [(1, 100_000, false), (2, 200_000, false)];
    watch.prices.extend([(1, (0, 20 << 20)), (2, (1, GB))]);
    let start = Instant::now();
    let read = |watch: &mut MemoryWatch, tick, cap| {
        watch.plan_at(
            vulkan_reading(2360 << 20, cap),
            &items,
            &BTreeSet::new(),
            start + EVERY * tick,
        );
    };
    assert!(watch.due(Some(3)));
    read(&mut watch, 0, 3);
    assert_eq!(watch.stand_ins, BTreeSet::from([2]));
    // The first item is admitted but still has no individual resident list.
    // Its reserved price still counts. It must not hold up the visible mesh.
    watch.visibility.observe(1, Class::Outside);
    assert!(watch.due(Some(8)));
    read(&mut watch, 1, 8);
    assert!(
        watch.stand_ins.is_empty(),
        "raising the cap left the visible mesh boxed"
    );
}

#[test]
fn vulkan_post_render_batches_fill_ninety_to_ninety_five_percent_without_flipping() {
    // Replay the reported 716 boxes at 2.4 GiB with 342 MiB of resident lists.
    const PARTS: u64 = 716;
    const PART_BYTES: u64 = 4 << 20; // generated equal-sized parts
    const RESIDENT: u64 = 342 << 20;
    const OTHER: u64 = (2458 << 20) - RESIDENT;
    let mut watch = MemoryWatch {
        stand_ins: (0..PARTS).collect(),
        own: Some(RESIDENT),
        ..Default::default()
    };
    watch.with_the_apps_waits();
    let mut items: Vec<_> = (0..PARTS).map(|id| (id, 100_000, false)).collect();
    for &(id, _, _) in &items {
        watch.prices.insert(id, (id as usize, PART_BYTES));
        watch.visibility.observe(
            id,
            if id >= PARTS / 2 {
                Class::Visible
            } else {
                Class::Outside
            },
        );
    }
    items.push((PARTS, 4_000_000, true)); // the geometry already drawn
    let start = Instant::now();
    let keep = BTreeSet::new();
    watch.plan_reading(
        vulkan_reading(3 * GB, 3),
        &items,
        &keep,
        RenderBudget::Uncoordinated,
        start,
    );
    let mut lag = [0; 2];
    let mut frame = |watch: &mut MemoryWatch, tick, cap| {
        let before = watch.stand_ins.clone();
        let built = PARTS - before.len() as u64;
        let reading = vulkan_reading(OTHER + RESIDENT + lag[0] * PART_BYTES, cap);
        lag = [lag[1], built];
        watch.own = Some(RESIDENT + built * PART_BYTES);
        watch.plan_at(reading, &items, &keep, start + tick * EVERY);
        assert!(watch.stand_ins.is_subset(&before), "reboxed at tick {tick}");
        if before != watch.stand_ins {
            for item in &mut items {
                item.2 = !watch.stand_ins.contains(&item.0);
                if item.2 {
                    watch.restoring.remove(&item.0);
                }
            }
        }
        before != watch.stand_ins
    };
    let changes: Vec<_> = (1..=120)
        .filter(|&tick| frame(&mut watch, tick, 3))
        .collect();
    let fraction = watch.last.unwrap().used as f64 / (3 * GB) as f64;
    assert!(
        (0.90..=0.95).contains(&fraction),
        "stopped at fraction {fraction}"
    );
    assert!(
        (0..PARTS / 2).all(|id| watch.stand_ins.contains(&id))
            && !watch.stand_ins.contains(&(PARTS / 2))
    );
    assert!(
        changes.len() > 1 && changes.windows(2).all(|w| w[1] - w[0] >= 3),
        "another batch was admitted before the previous charge reached the driver: {changes:?}"
    );
    assert!(changes.last().unwrap() < &100);
    let boxed = watch.stand_ins.len();
    assert!(watch.due(Some(8)));
    assert!(
        frame(&mut watch, 121, 8),
        "the higher limit must admit a batch immediately"
    );
    for tick in 122..=130 {
        frame(&mut watch, tick, 8);
    }
    assert!(watch.stand_ins.is_empty());
    println!(
        "Vulkan heap replay: {PARTS} boxes -> {boxed} at {:.2}% of 3 GiB -> 0 at 8 GiB",
        fraction * 100.
    );
}

#[test]
fn vulkan_falling_post_render_heap_cannot_restart_the_settle_wait_forever() {
    let mut watch = MemoryWatch {
        stand_ins: BTreeSet::from([7]),
        own: Some(0),
        ..Default::default()
    };
    watch.with_the_apps_waits();
    let start = Instant::now();
    let items = [(7, 100_000, false)];
    let keep = BTreeSet::new();
    watch.plan_reading(
        vulkan_reading(2 * GB, 3),
        &items,
        &keep,
        RenderBudget::Uncoordinated,
        start,
    );
    for tick in 1..=28 {
        let used = 2 * GB - u64::from(tick) * (2 << 20);
        watch.plan_at(vulkan_reading(used, 3), &items, &keep, start + EVERY * tick);
    }
    assert!(watch.stand_ins.is_empty());
}

#[test]
fn nearer_visible_part_gets_the_remaining_headroom() {
    use crate::graphics::budget_visibility::View;
    let mut app = crate::tests::box_app();
    let scene = &mut app.editor.scene;
    let far = scene.active().unwrap().id;
    let mesh = scene.active().unwrap().mesh.clone();
    scene.item_mut(far).unwrap().transform.translation.z = 8.;
    scene.new_mesh().unwrap();
    let near = scene.active().unwrap().id;
    scene.item_mut(near).unwrap().mesh = mesh;
    scene.item_mut(near).unwrap().transform.translation.z = 3.;
    let items = [(far, 100_000, false), (near, 100_000, false)];
    let mut camera = [0.; 24];
    camera[4] = 1.;
    camera[9] = 1.;
    camera[14] = 1.;
    camera[16] = 1.;
    camera[17] = 1.;
    camera[19] = 10.;
    let views = [View {
        camera: &camera,
        size: [800, 600],
        depth: None,
    }];
    let keep = BTreeSet::new();
    let mut watch = MemoryWatch {
        own: Some(0),
        stand_ins: BTreeSet::from([far, near]),
        ..Default::default()
    };
    watch
        .visibility
        .sample(scene, &items, &keep, &views, &watch.stand_ins);
    assert_eq!(watch.visibility.class(far), Class::Visible);
    assert_eq!(watch.visibility.class(near), Class::Visible);
    watch
        .prices
        .extend([(far, (0, 20 << 20)), (near, (0, 20 << 20))]);
    watch.plan(vulkan_reading(2800 << 20, 3), &items, &keep);
    assert_eq!(watch.stand_ins, BTreeSet::from([far]));
}
