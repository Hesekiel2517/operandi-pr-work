//! Weight map colours looked up on the graphics card draw what weights
//! carried by the corners drew, and editing weights builds nothing again.
use super::CARRIED;
use crate::graphics::drawing_equivalence_tests::wavy;
use crate::perf_drags_tests::{Bench, one, report};
use crate::*;
use glam::DVec3;
use operandi_core::{LinearFalloff, subdivision::Toggle};

/// Point `v`'s weight in map W: both signs, past the ends, some left out.
pub(crate) fn weight(v: u32, turn: f64) -> Option<f64> {
    (v % 7 != 3).then(|| 1.4 * (f64::from(v) * 0.37 + turn).sin())
}

pub(crate) fn set_weights(a: &mut Operandi, name: &str, turn: f64) {
    let mesh = &mut *a.editor.scene.active_mut().unwrap().mesh;
    let points = mesh.vertices.len() as u32;
    let map = (0..points).filter_map(|v| Some((v, weight(v, turn)?)));
    (mesh.attributes.point_weights).insert(name.into(), map.collect());
}

pub(crate) type Setup = fn(&mut Operandi);

pub(crate) fn app(state: egui_wgpu::RenderState, ctx: &Context, side: u32) -> Operandi {
    theme::install(ctx);
    let mut a = Operandi::empty();
    a.viewport_gpu = Some(gpu::ViewportGpu::new(state));
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh = wavy(side).into();
    a.camera.view = crate::camera::View::Perspective;
    a.frame(false);
    a.camera.yaw += 0.4;
    a.camera.pitch -= 0.3;
    a.run(Command::Mode(Mode::Polygon));
    set_weights(&mut a, "W", 0.);
    set_weights(&mut a, "Z", 2.);
    a.editor.selected_weight_map = Some("W".into());
    a.display.settings.drawing.weights = true;
    a
}

pub(crate) fn frame(a: &mut Operandi, ctx: &Context) {
    crate::tests::draw(a, ctx, vec2(900., 600.), vec![]);
}

pub(crate) fn picture(a: &Operandi) -> Vec<u8> {
    let views = a.viewport_gpu.as_ref().unwrap().read_views();
    views.into_iter().next().unwrap().2
}

/// Whether two pictures are the same but for a rounding step (1/255) in a
/// colour, which the other picture tests allow too. Prints how far apart
/// they are, and the first of the worst pixels in both.
pub(crate) fn same(now: &[u8], before: &[u8], what: &str) -> bool {
    const ROUNDING: u8 = 1;
    assert_eq!(now.len(), before.len(), "{what}");
    let apart = || now.iter().zip(before).map(|(p, q)| p.abs_diff(*q));
    let most = apart().max().unwrap_or(0);
    if most > 0 {
        let count = apart().filter(|d| *d > 0).count();
        let worst = apart().position(|d| d == most).unwrap() / 4;
        let pixel = |of: &[u8]| of[worst * 4..][..4].to_vec();
        println!(
            "{what}: {count} of {} bytes differ, by {most}/255 at most; pixel {worst} {:?}, was {:?}",
            now.len(),
            pixel(now),
            pixel(before)
        );
    }
    most <= ROUNDING
}

pub(crate) fn active(a: &Operandi) -> u64 {
    a.editor.scene.active().unwrap().id
}

/// Whether item `id` is drawn with corners that name their points.
fn looked_up(a: &Operandi, id: u64) -> bool {
    let key = &a.resident_cache.items[&id].key;
    assert_ne!(key.tints.looked_up.is_some(), key.tints.weights.is_some());
    key.tints.looked_up == Some(id)
}

#[test]
fn looked_up_weights_make_the_same_pictures() {
    let scenes: [(&str, Setup); 7] = [
        ("plain", |_| {}),
        ("polygons selected", |a| {
            a.editor.scene.selection.faces = vec![100, 101, 117, 5].into();
        }),
        ("item mode", |a| a.run(Command::Mode(Mode::Item))),
        ("Advanced", |a| {
            (a.display).set_style(crate::view_display::Style::Advanced, false);
        }),
        ("Subdivision", |a| {
            a.run(Command::ToggleSubdivision(Toggle::Subdivision));
        }),
        ("Catmull-Clark", |a| {
            a.run(Command::ToggleSubdivision(Toggle::CatmullClark));
        }),
        ("another map", |a| {
            a.editor.selected_weight_map = Some("Z".into());
        }),
    ];
    let mut differ = Vec::new();
    for (name, setup) in scenes {
        let [now, before] = [false, true].map(|carried| {
            let state = crate::performance_tests::headless_gpu()?;
            CARRIED.set(carried);
            let ctx = Context::default();
            let mut a = app(state, &ctx, 16);
            frame(&mut a, &ctx);
            setup(&mut a);
            let mut pictures = Vec::new();
            for turn in [0., 1.] {
                set_weights(&mut a, "W", turn);
                for _ in 0..3 {
                    frame(&mut a, &ctx);
                }
                assert_eq!(looked_up(&a, active(&a)), !carried, "{name}");
                pictures.push(picture(&a));
            }
            CARRIED.set(false);
            a.display.settings.drawing.weights = false;
            frame(&mut a, &ctx);
            assert!(!pictures.contains(&picture(&a)), "{name}: no colours");
            Some(pictures)
        });
        let (Some(now), Some(before)) = (now, before) else {
            println!("no graphics device");
            return;
        };
        for (now, before) in now.iter().zip(&before) {
            if !same(now, before, name) {
                differ.push(name);
            }
        }
    }
    assert!(differ.is_empty(), "the pictures differ: {differ:?}");
}

/// The point of it: a weight brush's step, and another map, send the list
/// and not the mesh.
#[test]
fn a_changed_weight_builds_nothing_again() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device");
        return;
    };
    const SIDE: u32 = 150;
    let ctx = Context::default();
    let mut a = app(state, &ctx, SIDE);
    for _ in 0..3 {
        frame(&mut a, &ctx);
    }
    let points = a.editor.scene.active().unwrap().mesh.vertices.len() as u64;
    let work = |a: &Operandi| {
        let gpu = a.viewport_gpu.as_ref().unwrap();
        (a.resident_cache.builds(), gpu.uploaded_bytes())
    };
    let steps: [(&str, Setup); 3] = [
        ("a weight", |a| set_weights(a, "W", 1.)),
        ("a map", |a| {
            a.editor.selected_weight_map = Some("Z".into());
        }),
        ("back", |a| a.editor.selected_weight_map = Some("W".into())),
    ];
    for (name, step) in steps {
        let ((builds, sent), before) = (work(&a), picture(&a));
        step(&mut a);
        frame(&mut a, &ctx);
        assert!(picture(&a) != before, "{name} shows");
        let (now, bytes) = work(&a);
        assert_eq!(now, builds, "{name}");
        // The list, padded to whole rows.
        assert!(bytes - sent < 2 * points, "{name}: {}", bytes - sent);
    }
    // Nothing changed: nothing sent.
    let still = work(&a);
    frame(&mut a, &ctx);
    assert_eq!(work(&a), still);
}

/// Only one mesh has the list. Picking another mesh builds neither again;
/// the other takes the list when its weights are edited.
#[test]
fn the_edited_mesh_has_the_list() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device");
        return;
    };
    let ctx = Context::default();
    let mut a = app(state, &ctx, 8);
    let first = active(&a);
    frame(&mut a, &ctx);
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh = wavy(9).into();
    let second = active(&a);
    frame(&mut a, &ctx);
    assert!(looked_up(&a, first), "the new mesh has no weights");
    set_weights(&mut a, "W", 0.5);
    frame(&mut a, &ctx);
    assert!(looked_up(&a, second) && !looked_up(&a, first));
    let builds = a.resident_cache.builds();
    a.run(Command::SelectItem(Some(first)));
    assert_eq!(active(&a), first);
    frame(&mut a, &ctx);
    assert!(looked_up(&a, second) && !looked_up(&a, first));
    assert_eq!(a.resident_cache.builds(), builds);
    set_weights(&mut a, "W", 0.7);
    frame(&mut a, &ctx);
    assert!(looked_up(&a, first) && !looked_up(&a, second));
}

/// A falloff takes the list and gives it back; distortion colours need the
/// room a point's number takes, so weights are carried beside them.
#[test]
fn a_falloff_or_distortion_goes_first() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device");
        return;
    };
    let ctx = Context::default();
    let mut a = app(state, &ctx, 16);
    frame(&mut a, &ctx);
    let id = active(&a);
    let weights = picture(&a);
    a.run(Command::SpatialFalloff(Some(Falloff::Linear(
        LinearFalloff {
            end: DVec3::X,
            ..Default::default()
        },
    ))));
    frame(&mut a, &ctx);
    let tints = |a: &Operandi| a.resident_cache.items[&id].key.tints.clone();
    assert_eq!((tints(&a).falloff, tints(&a).looked_up), (Some(id), None));
    assert!(picture(&a) != weights, "the falloff shows");
    a.run(Command::SpatialFalloff(None));
    frame(&mut a, &ctx);
    assert!(looked_up(&a, id));
    assert!(picture(&a) == weights, "the weights are back");
    a.display.settings.drawing.distortion = true;
    frame(&mut a, &ctx);
    assert!(!looked_up(&a, id));
    let what = "weights win over distortion";
    assert!(same(&picture(&a), &weights, what), "{what}");
}

/// Whole-frame times while a weight map is painted on a big mesh, the way
/// it is drawn now and with corners that carry their weights: `cargo test
/// --release -p operandi-app weight_map_big_mesh_frames -- --ignored
/// --nocapture`. OPERANDI_WEIGHT_SIDES picks the grids (quads a side).
#[test]
#[ignore = "opt-in whole-frame timings; run in release with --nocapture"]
fn weight_map_big_mesh_frames() {
    paint_frames(|_| {}, |on| CARRIED.set(on));
}

/// Whole-frame times orbiting and painting weights on big meshes set up with
/// `setup`, with `carried` turning the old way on and off.
pub(crate) fn paint_frames(setup: Setup, carried_way: fn(bool)) {
    let sides = std::env::var("OPERANDI_WEIGHT_SIDES").unwrap_or("140,315,1000".into());
    for side in sides.split(',').map(|s| s.parse::<u32>().unwrap()) {
        for carried in [true, false] {
            carried_way(carried);
            let state = crate::performance_tests::headless_gpu().expect("graphics device");
            let ctx = Context::default();
            let device = state.device.clone();
            let mut a = app(state, &ctx, side);
            setup(&mut a);
            ctx.data_mut(|d| d.insert_temp(Id::new("simulation-scale"), 2f32));
            let b = Bench {
                ctx,
                device,
                size: vec2(1440., 900.),
            };
            let points = a.editor.scene.active().unwrap().mesh.vertices.len();
            let way = if carried { "carried" } else { "looked_up" };
            let name = format!("{points}/{way}");
            one(&format!("{name}/first"), b.frame(&mut a, vec![]));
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
            // A hundred points a step, as a brush changes.
            let mut paint: Vec<f64> = (0..20)
                .map(|step| {
                    let mesh = &mut *a.editor.scene.active_mut().unwrap().mesh;
                    let map = mesh.attributes.point_weights.get_mut("W").unwrap();
                    map.extend((step * 100..step * 100 + 100).map(|v| (v, 1.)));
                    b.frame(&mut a, vec![])
                })
                .collect();
            report(&format!("{name}/paint"), &mut paint);
            carried_way(false);
        }
    }
}
