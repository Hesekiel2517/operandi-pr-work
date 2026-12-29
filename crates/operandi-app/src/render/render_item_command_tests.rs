//! `operandi.render.showItem`: the Render item from any panel, on the tab a
//! kit's button names (render_item_command.rs).
use crate::panel_popover::PopPanel;
use crate::panel_registry::PanelKind;
use crate::render_item_ui::{FRAME_TAB, GI_TAB, SETTINGS_TAB};
use crate::render_item_ui_tests::{field_rects, renderer_panel};
use crate::tests::{box_app, draw};
use crate::*;
use operandi_core::kit_render;
use serde_json::json;

const SIZE: Vec2 = vec2(1440., 900.);

/// The app with the Items list in front and a mesh selected.
fn app() -> (Operandi, Context) {
    let mut a = box_app();
    let ctx = Context::default();
    theme::install(&ctx);
    settle(&mut a, &ctx);
    assert!(!a.front_panel(PanelKind::ShaderTree));
    (a, ctx)
}

fn settle(a: &mut Operandi, ctx: &Context) {
    for _ in 0..2 {
        draw(a, ctx, SIZE, vec![]);
    }
}

/// Why the last line failed, as a script's error says it.
fn refused(a: &Operandi) -> String {
    let last = a.history.log.records.back().unwrap();
    assert!(!last.ok, "{} worked", a.status);
    a.status.clone()
}

fn state(a: &Operandi, line: &str) -> serde_json::Value {
    a.window_query(&format!("operandi.command.state line:{{{line}}}"))
        .unwrap()
        .unwrap()
}

#[test]
fn it_shows_the_render_item_from_another_panel() {
    let (mut a, ctx) = app();
    let (item, steps) = (a.editor.scene.selection.item, a.editor.history.undo.len());
    a.execute("operandi.render.showItem tab:{global illumination}");
    settle(&mut a, &ctx);
    assert!(a.render_item_selected());
    assert!(a.front_panel(PanelKind::ShaderTree) && a.front_panel(PanelKind::Properties));
    assert_eq!(a.properties_tab, GI_TAB);
    assert!(field_rects(&mut a, &ctx).contains_key("Ambient Intensity"));
    // Only what is on show changed.
    assert_eq!(a.editor.scene.selection.item, item);
    assert_eq!(a.editor.history.undo.len(), steps);
    // Without a tab, the one on show stays.
    a.execute("operandi.render.showItem");
    settle(&mut a, &ctx);
    assert_eq!(a.properties_tab, GI_TAB);
}

#[test]
fn a_tab_the_render_item_lacks_is_refused_with_its_tabs() {
    let (mut a, ctx) = app();
    let shown = a.properties_tab.clone();
    a.execute("operandi.render.showItem tab:Kernel");
    settle(&mut a, &ctx);
    let said = refused(&a);
    assert!(
        said.contains("no tab Kernel; it has Frame, Settings"),
        "{said}"
    );
    assert!(!a.render_item_selected());
    assert!(!a.front_panel(PanelKind::ShaderTree));
    assert_eq!(a.properties_tab, shown);
    // A button with that line is greyed, and says why.
    let kernel = state(&a, "operandi.render.showItem tab:Kernel");
    assert_eq!(kernel["enabled"], json!(false), "{kernel}");
    assert!(kernel.to_string().contains("no tab Kernel"), "{kernel}");
    let frame = state(&a, "operandi.render.showItem tab:Frame");
    assert_eq!(frame["enabled"], json!(true), "{frame}");
}

#[test]
fn a_kit_renderer_s_own_tab_opens_while_it_is_picked() {
    let _turn = crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let (mut a, ctx, mut renderer) = renderer_panel();
    renderer.settings[0].tab = Some("Kernel".into());
    // The Render item has a Settings tab already.
    renderer.settings[1].tab = Some(SETTINGS_TAB.into());
    kit_render::set_kit_renderers(vec![renderer]);
    // Not yet picked.
    a.execute("operandi.render.showItem tab:Kernel");
    let before = refused(&a);
    a.execute("operandi.render.renderer name:fake.fast");
    a.upper_frame.show_page(0);
    settle(&mut a, &ctx);
    a.execute("operandi.render.showItem tab:Kernel");
    settle(&mut a, &ctx);
    let kernel = (a.properties_tab.clone(), field_rects(&mut a, &ctx));
    a.execute("operandi.render.showItem tab:{Fast Settings}");
    settle(&mut a, &ctx);
    let own = field_rects(&mut a, &ctx);
    a.execute("operandi.render.showItem tab:Settings");
    settle(&mut a, &ctx);
    let ours = field_rects(&mut a, &ctx);
    // With Cycles back, its tab is gone: the first one shows.
    a.execute("operandi.render.showItem tab:Kernel");
    a.execute("operandi.render.renderer name:cycles");
    settle(&mut a, &ctx);
    kit_render::set_kit_renderers(Vec::new());
    assert!(before.contains("no tab Kernel"), "{before}");
    assert_eq!(kernel.0, "Kernel");
    assert!(kernel.1.contains_key("Enable Tiny Prim Culling"));
    assert!(own.contains_key("Maximum Number of Lights"));
    assert!(!own.contains_key("Maximum Quality"));
    assert!(ours.contains_key("Maximum Quality"));
    assert_eq!(a.properties_tab, FRAME_TAB);
}

#[test]
fn properties_opens_beside_the_shader_tree_when_they_share_a_group() {
    let (mut a, ctx) = app();
    a.lower_frame.tabs.retain(|t| *t != PanelKind::Properties);
    a.upper_frame.add(PanelKind::Properties);
    settle(&mut a, &ctx);
    for _ in 0..2 {
        a.execute("operandi.render.showItem tab:Settings");
        assert!(a.front_panel(PanelKind::ShaderTree));
        // Asking again leaves it open.
        let open = a.panel_popovers.active.as_ref().map(|p| p.panel.clone());
        assert_eq!(open, Some(PopPanel::Kind(PanelKind::Properties)));
    }
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(a.render_item_selected());
    assert_eq!(a.properties_tab, SETTINGS_TAB);
}
