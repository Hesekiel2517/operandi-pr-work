//! GitHub #41: the Render item's rows are channel rows: every setting has
//! its light, a light click keys it, and Copy, Paste and render passes
//! reach it.
use crate::render_item_ui::{FRAME_TAB, GI_TAB, PERFORMANCE_TAB, PREVIEW_TAB, SETTINGS_TAB};
use crate::shading_panel::ShaderKey;
use crate::tests::{box_app, draw, pointer};
use crate::*;
use operandi_core::channels::ChannelType;
use operandi_core::render_channels::{CHANNELS, GLARE, key};
use std::collections::BTreeSet;

const SIZE: Vec2 = vec2(1440., 900.);
/// Sections that start folded; their rows aren't drawn then.
const FOLDED: [&str; 6] = [
    "Volumes",
    "Advanced Sampling",
    "Fast GI",
    "Path Guiding",
    "Light Paths",
    "Acceleration",
];

/// An app with the Render item selected and `tab` showing.
fn app(tab: &str) -> (Operandi, Context) {
    let mut a = box_app();
    let ctx = Context::default();
    theme::install(&ctx);
    a.upper_frame.show_page(1);
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    let row = (a.shading.tree.rects.iter())
        .find(|(k, _)| *k == ShaderKey::Section("Render"))
        .map(|(_, r)| r.center())
        .expect("the Render row is drawn");
    click(&mut a, &ctx, row);
    assert!(a.render_item_selected());
    a.properties_tab = tab.into();
    draw(&mut a, &ctx, SIZE, vec![]);
    (a, ctx)
}

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    let press = |on| pointer(at, on, Modifiers::NONE);
    let events = vec![Event::PointerMoved(at), press(true), press(false)];
    draw(a, ctx, SIZE, events);
    draw(a, ctx, SIZE, vec![]);
}

/// Where the label ("channel") or the "light" of setting `name`'s row is.
fn row_part(a: &mut Operandi, ctx: &Context, part: &str, name: &str) -> Rect {
    crate::ui_inventory::take_rects();
    draw(a, ctx, SIZE, vec![]);
    let rects = crate::ui_inventory::take_rects();
    *rects
        .get(&format!("{part} {}", key(name).text()))
        .unwrap_or_else(|| panic!("no channel row {name}: {:?}", rects.keys()))
}

/// The Render item's channels in the rows `show` draws.
fn rows(a: &mut Operandi, show: impl FnOnce(&mut Operandi, &mut Ui)) -> Vec<String> {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut show = Some(show);
    let mut seen = Vec::new();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(show) = show.take() {
                seen = crate::form::rows::capture_channels(|| show(a, ui));
            }
        });
    });
    seen
}

/// Every setting that can hold a key has a channel row, and no two rows of
/// a tab name the same channel.
#[test]
fn every_render_setting_has_a_channel_row() {
    let (mut a, _) = app(FRAME_TAB);
    for name in FOLDED {
        if crate::form::rows::is_folded(name, true) {
            crate::form::rows::flip(name);
        }
    }
    let mut seen = Vec::new();
    for tab in [
        FRAME_TAB,
        SETTINGS_TAB,
        GI_TAB,
        PERFORMANCE_TAB,
        PREVIEW_TAB,
    ] {
        let tab_rows = rows(&mut a, |a, ui| a.render_item_rows(ui, tab));
        let once: BTreeSet<&String> = tab_rows.iter().collect();
        assert_eq!(once.len(), tab_rows.len(), "{tab}: a channel on two rows");
        seen.extend(tab_rows);
    }
    seen.extend(rows(&mut a, Operandi::image_processing_tab));
    seen.extend(rows(&mut a, |a, ui| {
        a.output_denoise_row(ui);
    }));
    for name in FOLDED {
        crate::form::rows::flip(name);
    }
    let drawn: BTreeSet<&String> = seen.iter().collect();
    let mut wanted = BTreeSet::new();
    for c in CHANNELS.iter().chain(GLARE) {
        match c.ty {
            ChannelType::Text | ChannelType::ItemRef => {}
            ChannelType::Colour => {
                wanted.extend(["r", "g", "b"].map(|p| key(&format!("{}.{p}", c.name)).text()))
            }
            _ => {
                wanted.insert(key(c.name).text());
            }
        }
    }
    let missing: Vec<_> = wanted.iter().filter(|w| !drawn.contains(w)).collect();
    assert!(missing.is_empty(), "no row for {missing:?}");
}

/// A click on the light keys the setting; dragging it on another frame
/// adds a key, one undo step for the drag.
#[test]
fn a_light_click_keys_a_setting_and_a_drag_updates_it() {
    let (mut a, ctx) = app(SETTINGS_TAB);
    let k = key("diffuseDepth");
    let light = row_part(&mut a, &ctx, "light", "diffuseDepth").center();
    click(&mut a, &ctx, light);
    assert!(a.editor.scene.animation.has_keys(&k), "{}", a.status);
    a.execute("operandi.time.set frame:10");
    crate::ui_inventory::take_rects();
    draw(&mut a, &ctx, SIZE, vec![]);
    let field = crate::ui_inventory::take_rects()["Diffuse Depth"].center();
    let steps = a.editor.history.undo.len();
    let before = a.editor.scene.render.diffuse_depth;
    let press = |at, on| pointer(at, on, Modifiers::NONE);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(field), press(field, true)],
    );
    for i in 1..=10 {
        let to = field + vec2(10. * i as f32, 0.);
        draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(to)]);
    }
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![press(field + vec2(100., 0.), false)],
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    let after = a.editor.scene.render.diffuse_depth;
    assert!(after > before, "{before} -> {after}");
    assert_eq!(
        a.editor.scene.animation.channels[&k].curve.times().count(),
        2
    );
    assert_eq!(a.editor.history.undo.len(), steps + 1, "one step");
    a.execute("operandi.time.set frame:0");
    assert_eq!(a.editor.scene.render.diffuse_depth, before);
}

/// Cmd+C and Cmd+V over the Render item's rows use its channels, though no
/// item is selected for them.
#[test]
fn cmd_c_and_cmd_v_work_over_the_render_items_rows() {
    let (mut a, ctx) = app(SETTINGS_TAB);
    a.execute("item.channel layer:0 name:diffuseDepth value:21");
    let from = row_part(&mut a, &ctx, "channel", "diffuseDepth").center();
    click(&mut a, &ctx, from);
    draw(&mut a, &ctx, SIZE, vec![Event::Copy]);
    assert_eq!(a.editor.anim.channel_clipboard.len(), 1, "{}", a.status);
    let to = row_part(&mut a, &ctx, "channel", "reflectionDepth").center();
    click(&mut a, &ctx, to);
    draw(&mut a, &ctx, SIZE, vec![Event::Paste(String::new())]);
    assert_eq!(a.editor.scene.render.reflection_depth, 21, "{}", a.status);
    // With nothing selected the copied names take the paste.
    a.execute("item.channel layer:0 name:diffuseDepth value:3");
    a.execute("operandi.channel.select channel:none");
    draw(&mut a, &ctx, SIZE, vec![]);
    draw(&mut a, &ctx, SIZE, vec![Event::Paste(String::new())]);
    assert_eq!(a.editor.scene.render.diffuse_depth, 21, "{}", a.status);
}

/// Picking a keyed setting shows it in the Graph Editor's list, and both
/// that and the timeline call its owner by name.
#[test]
fn the_animation_editors_show_a_picked_setting_by_name() {
    let (mut a, _) = app(SETTINGS_TAB);
    let k = key("samples");
    assert!(a.graph_list().iter().all(|(id, _)| *id != k.item));
    a.execute("operandi.channel.select channel:layer:0:samples");
    let list = a.graph_list();
    let (_, names) = list.iter().find(|(id, _)| *id == k.item).unwrap();
    assert!(names.iter().any(|n| n == "samples"), "{names:?}");
    let name = |id| crate::anim::channel_panel_ui::owner_name(&a.editor.scene, id);
    assert_eq!(name(k.item), "Render");
    let layer = a.editor.scene.shader_tree.nodes.iter().next().unwrap();
    let id = operandi_core::animation::ChannelKey::layer(layer.id, "opacity").item;
    assert_eq!(name(id), layer.name);
}
