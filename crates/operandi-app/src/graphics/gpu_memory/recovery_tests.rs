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
        (1, 26, true),
        (2, 12, true),
        (3, 15, true),
        (4, 30, true),
        (5, 13, true),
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
        (125, vec![1]),
        (116, vec![0, 1]),
        (103, vec![0, 1, 2]),
        (90, vec![0, 1, 2, 3]),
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
    assert_eq!(capped(reading, None, 12).budget, 12 * GB);
    assert_eq!(capped(reading, Some(6 * GB), 12).budget, 6 * GB);
    assert_eq!(capped(reading, None, 48), reading);
    let mut watch = MemoryWatch::default();
    assert!(watch.due(0));
    assert!(!watch.due(0));
    assert!(watch.due(12));
    assert!(watch.due(0));
}
