//! The Vertex Map style's colours looked up on the graphics card draw what
//! colours carried by the corners drew, and editing the map builds nothing.
use super::super::looked_up_weights::tests::{
    Setup, active, app, frame, paint_frames, picture, same, set_weights,
};
use super::{CARRIED, MOST, POINT, POLYGON, numbered};
use crate::view_display::Style;
use crate::*;
use operandi_core::subdivision::Toggle;

/// `looked_up_weights`' mesh in the Vertex Map style, its weight map W
/// picked and Show Weight Maps off.
fn styled(a: &mut Operandi) {
    a.display.settings.drawing.weights = false;
    a.display.set_style(Style::VertexMap, false);
}

/// Colour map C, some points left out, picked.
fn set_colours(a: &mut Operandi, turn: f64) {
    let mesh = &mut *a.editor.scene.active_mut().unwrap().mesh;
    let channel = |v: u32, k: f64| 0.5 + 0.6 * (f64::from(v) * k + turn).sin();
    let map = (0..mesh.vertices.len() as u32)
        .filter(|v| v % 5 != 2)
        .map(|v| {
            let [r, g, b] = [0.31, 0.17, 0.53].map(|k| channel(v, k));
            (v, glam::DVec4::new(r, g, b, 1.))
        });
    (mesh.attributes.point_colors).insert("C".into(), map.collect());
    a.editor.picked_color_maps = vec!["C".into()];
    a.editor.color_map_shown = true;
}

/// Whether item `id` is drawn with corners that name their points.
fn looked_up(a: &Operandi, id: u64) -> bool {
    let tints = &a.resident_cache.items[&id].key.tints;
    assert_ne!(
        tints.colours_looked_up.is_some(),
        tints.vertex_map.is_some()
    );
    tints.colours_looked_up == Some(id)
}

#[test]
fn looked_up_colours_make_the_same_pictures() {
    let scenes: [(&str, Setup); 9] = [
        ("weights", |_| {}),
        ("a colour map", |a| set_colours(a, 0.3)),
        ("polygons selected", |a| {
            a.editor.scene.selection.faces = vec![100, 101, 117, 5].into();
        }),
        ("locked, some selected", |a| {
            let item = a.editor.scene.active_mut().unwrap();
            item.elements.locked.faces = (40..60).collect();
            a.editor.scene.selection.faces = vec![45, 46, 90].into();
        }),
        ("item mode", |a| a.run(Command::Mode(Mode::Item))),
        ("Subdivision", |a| {
            a.run(Command::ToggleSubdivision(Toggle::Subdivision));
        }),
        ("Catmull-Clark", |a| {
            a.run(Command::ToggleSubdivision(Toggle::CatmullClark));
        }),
        ("another weight map", |a| {
            a.editor.selected_weight_map = Some("Z".into());
        }),
        ("weight map shown too", |a| {
            a.display.settings.drawing.weights = true;
        }),
    ];
    let mut differ = Vec::new();
    for (name, setup) in scenes {
        let [now, before] = [false, true].map(|carried| {
            let state = crate::performance_tests::headless_gpu()?;
            CARRIED.set(carried);
            let ctx = Context::default();
            let mut a = app(state, &ctx, 16);
            styled(&mut a);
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

/// The point of it: a changed weight or colour, and another map, send the
/// list and not the mesh.
#[test]
fn a_changed_map_builds_nothing_again() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device");
        return;
    };
    const SIDE: u32 = 150;
    let ctx = Context::default();
    let mut a = app(state, &ctx, SIDE);
    styled(&mut a);
    for _ in 0..3 {
        frame(&mut a, &ctx);
    }
    let points = a.editor.scene.active().unwrap().mesh.vertices.len() as u64;
    let work = |a: &Operandi| {
        let gpu = a.viewport_gpu.as_ref().unwrap();
        (a.resident_cache.builds(), gpu.uploaded_bytes())
    };
    let steps: [(&str, Setup); 4] = [
        ("a weight", |a| set_weights(a, "W", 1.)),
        ("another map", |a| {
            a.editor.selected_weight_map = Some("Z".into());
        }),
        ("a colour map", |a| set_colours(a, 0.)),
        ("a colour", |a| set_colours(a, 1.)),
    ];
    for (name, step) in steps {
        let ((builds, sent), before) = (work(&a), picture(&a));
        step(&mut a);
        frame(&mut a, &ctx);
        assert!(picture(&a) != before, "{name} shows");
        let (now, bytes) = work(&a);
        assert_eq!(now, builds, "{name}");
        // Four bytes a point, padded to whole rows.
        let list = 4 * points..8 * points;
        assert!(list.contains(&(bytes - sent)), "{name}: {}", bytes - sent);
    }
    // Nothing changed: nothing sent.
    let still = work(&a);
    frame(&mut a, &ctx);
    assert_eq!(work(&a), still);
}

/// A map with values per corner has no place in a list by point: the corners
/// carry its colours, and naming points comes back with the other map.
#[test]
fn a_map_by_corner_is_carried() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device");
        return;
    };
    let ctx = Context::default();
    let mut a = app(state, &ctx, 8);
    styled(&mut a);
    frame(&mut a, &ctx);
    let id = active(&a);
    assert!(looked_up(&a, id));
    let by_point = picture(&a);
    let mesh = &mut *a.editor.scene.active_mut().unwrap().mesh;
    let rows = (mesh.faces.iter())
        .map(|f| (0..f.vertices.len()).map(|c| Some(c as f64 / 3.)).collect())
        .collect();
    mesh.attributes.corner_weights.insert("K".into(), rows);
    a.editor.selected_weight_map = Some("K".into());
    frame(&mut a, &ctx);
    assert!(!looked_up(&a, id));
    assert!(picture(&a) != by_point, "the corners' map shows");
    a.editor.selected_weight_map = Some("W".into());
    frame(&mut a, &ctx);
    assert!(looked_up(&a, id));
    assert!(picture(&a) == by_point, "the points' map is back");
}

/// Only one mesh has the list, the last one whose map was edited; picking
/// another builds neither again.
#[test]
fn the_edited_mesh_has_the_list() {
    let Some(state) = crate::performance_tests::headless_gpu() else {
        println!("no graphics device");
        return;
    };
    let ctx = Context::default();
    let mut a = app(state, &ctx, 8);
    styled(&mut a);
    let first = active(&a);
    frame(&mut a, &ctx);
    a.run(Command::NewMesh);
    a.editor.scene.active_mut().unwrap().mesh =
        crate::graphics::drawing_equivalence_tests::wavy(9).into();
    let second = active(&a);
    frame(&mut a, &ctx);
    set_weights(&mut a, "W", 0.5);
    frame(&mut a, &ctx);
    assert!(looked_up(&a, second) && !looked_up(&a, first));
    let builds = a.resident_cache.builds();
    a.run(Command::SelectItem(Some(first)));
    frame(&mut a, &ctx);
    assert!(looked_up(&a, second) && !looked_up(&a, first));
    assert_eq!(a.resident_cache.builds(), builds);
}

/// Every mark a polygon can have leaves room for the kind of number, and
/// comes back as the shader reads it (`op_map_colour`).
#[test]
fn a_number_and_the_mark_share_a_corners_colour() {
    let dots = crate::gpu::selection_dots::mark;
    let marks = [
        super::super::NO_MARK,
        super::super::HIGHLIGHT_MARK,
        crate::gpu::wire_marks::LOCKED_MARK,
        dots(false, false),
        dots(true, false),
        dots(false, true),
        dots(true, true),
    ];
    for mark in marks {
        for (point, kind) in [(Some(MOST as u32 - 2), POINT), (None, POLYGON)] {
            let [r, g, b, a] = numbered(70_000, point, mark).to_array();
            let number = u32::from_le_bytes([r, g, b, 0]);
            assert_eq!(number, point.unwrap_or(70_000));
            let read = if a > 127 { 255 - a } else { a & 7 };
            assert_eq!(read, kind);
            assert_eq!(if a > 127 { 255 } else { a - read }, mark);
        }
    }
}

/// `weight_map_big_mesh_frames` in the Vertex Map style: `cargo test
/// --release -p operandi-app vertex_map_big_mesh_frames -- --ignored
/// --nocapture`.
#[test]
#[ignore = "opt-in whole-frame timings; run in release with --nocapture"]
fn vertex_map_big_mesh_frames() {
    paint_frames(styled, |on| CARRIED.set(on));
}
