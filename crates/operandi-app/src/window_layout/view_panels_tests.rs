//! Any panel in the view area (view_panels.rs): picked by the content
//! arrow's command or the strip, saved with the layout, shown in one place
//! at a time, and back to a view.
use crate::layouts_tests::{SIZE, data_root, frames, launch};
use crate::panel_registry::{PanelKind, REGISTRY};
use crate::tests::{draw, pointer};
use crate::window_layout::{view_panels, zone_kit_views};
use crate::window_pie::{Content, ZONE, Zone};
use crate::*;
use operandi_layout::Pane;
use std::path::Path;

fn start(root: &Path) -> (Operandi, Context) {
    let ctx = Context::default();
    let mut a = launch(root, &ctx);
    frames(&mut a, &ctx, 2);
    (a, ctx)
}

fn pick(a: &mut Operandi, ctx: &Context, kind: &str, key: u32) {
    a.execute(&format!("operandi.panel.kind {{{kind}}} panel:{key}"));
    frames(a, ctx, 2);
}

/// The panels in the view area, by slot key.
fn panels(a: &Operandi) -> Vec<(u32, Content)> {
    let panes = a.views.panes().into_iter();
    panes
        .filter_map(|p| {
            let key = view_panels::view_area_key(&a.views, p)?;
            Some((key, Operandi::pane_content(&a.views, p)?))
        })
        .collect()
}

fn the_panel(a: &Operandi) -> (u32, Content) {
    let all = panels(a);
    assert_eq!(all.len(), 1, "{all:?}: {}", a.status);
    all[0]
}

fn click_strip(a: &mut Operandi, ctx: &Context, pane: Pane, content: Content) {
    let strip = a.window_pie.strips[&pane];
    let mut at = None;
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            at = zone_kit_views::buttons(ui, None, strip, strip.right())
                .iter()
                .find(|b| b.content == content)
                .map(|b| b.rect.center());
        });
    });
    let at = at.expect("the strip has its button");
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(a, ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
    draw(a, ctx, SIZE, vec![pointer(at, false, Modifiers::NONE)]);
    frames(a, ctx, 2);
}

#[test]
fn every_panel_takes_a_views_place_and_gives_it_back() {
    let (mut a, ctx) = start(&data_root());
    let columns = (a.upper_frame.tabs.clone(), a.lower_frame.tabs.clone());
    let mut key = a.active_view;
    for t in REGISTRY.iter().filter(|t| t.kind != PanelKind::Timeline) {
        pick(&mut a, &ctx, t.name, key);
        let (now, content) = the_panel(&a);
        assert_eq!(content, Content::Panel(t.kind), "{}", a.status);
        a.views.validate().unwrap();
        key = now;
    }
    // By its strip, with every zone shut.
    click_strip(&mut a, &ctx, Pane::DockTab(key), Content::View3d);
    assert_eq!(panels(&a), [], "{}", a.status);
    assert_eq!(a.upper_frame.tabs, columns.0);
    assert_eq!(a.lower_frame.tabs, columns.1);
}

#[test]
fn a_side_columns_tab_is_in_the_view_or_in_its_column() {
    let (mut a, ctx) = start(&data_root());
    let key = a.active_view;
    pick(&mut a, &ctx, "Properties", key);
    assert!(!a.lower_frame.contains(PanelKind::Properties));
    // A zone opening leaves it there; the zone taking it turns the place
    // back into a view.
    a.execute(&format!("{ZONE} zone:lower show:Schematic"));
    frames(&mut a, &ctx, 2);
    assert_eq!(the_panel(&a).1, Content::Panel(PanelKind::Properties));
    assert!(!a.lower_frame.contains(PanelKind::Properties));
    a.execute(&format!("{ZONE} zone:right show:Properties"));
    frames(&mut a, &ctx, 2);
    assert!(a.zone_open(Zone::Right), "{}", a.status);
    assert_eq!(panels(&a), []);
    // And from the zone into a view.
    let key = a.active_view;
    pick(&mut a, &ctx, "Properties", key);
    assert!(!a.zone_open(Zone::Right) && a.zone_open(Zone::Lower));
    assert_eq!(the_panel(&a).1, Content::Panel(PanelKind::Properties));
    // Closing it brings back a view and the column's tab.
    a.close_registry_panel(PanelKind::Properties).unwrap();
    frames(&mut a, &ctx, 2);
    assert_eq!(panels(&a), []);
    assert!(a.lower_frame.contains(PanelKind::Properties));
}

#[test]
fn the_zones_open_beside_a_panel_that_is_the_only_view() {
    let (mut a, ctx) = start(&data_root());
    for pane in a.views.panes() {
        if pane.view_key().is_some() && pane.key() != Some(a.active_view) {
            a.views.remove(pane).unwrap();
        }
    }
    let key = a.active_view;
    pick(&mut a, &ctx, "Schematic", key);
    for zone in [Zone::Left, Zone::Right] {
        a.execute(&zone.line());
        frames(&mut a, &ctx, 2);
        assert!(a.zone_open(zone), "{zone:?}: {}", a.status);
    }
    // Without panel: the line acts on that place.
    a.execute("operandi.panel.kind {3D View}");
    frames(&mut a, &ctx, 2);
    assert_eq!(panels(&a), [], "{}", a.status);
    assert!(a.zone_open(Zone::Left) && a.zone_open(Zone::Right));
}

#[test]
fn a_split_view_shows_a_panel_and_the_layout_keeps_it() {
    let root = data_root();
    let (mut a, ctx) = start(&root);
    a.split_panel(a.active_view, operandi_layout::Side::Right);
    frames(&mut a, &ctx, 2);
    let views = a.views.views().len();
    let columns = |a: &Operandi| (a.upper_frame.tabs.clone(), a.lower_frame.tabs.clone());
    let before = columns(&a);
    let key = a.active_view;
    for kind in ["Items", "Channels"] {
        let key = panels(&a).first().map_or(key, |p| p.0);
        pick(&mut a, &ctx, kind, key);
        assert_eq!(a.views.views().len(), views - 1);
        // A layout file and back.
        let doc = a.capture_layout().unwrap();
        a.apply_layout_doc(&doc).unwrap();
        frames(&mut a, &ctx, 2);
        let (key, content) = the_panel(&a);
        assert_eq!(Some(content), Content::named(kind));
        assert_eq!(a.views.views().len(), views - 1);
        // It is in one place, and its tab still knows its column.
        let Content::Panel(panel) = content else {
            panic!("{content:?}");
        };
        assert!(!a.upper_frame.contains(panel) && !a.lower_frame.contains(panel));
        pick(&mut a, &ctx, "3D View", key);
        assert_eq!(columns(&a), before, "{kind}");
        let view = a.active_view;
        pick(&mut a, &ctx, kind, view);
    }
}

#[test]
fn a_maximised_view_hides_the_panels_beside_it() {
    let (mut a, ctx) = start(&data_root());
    a.split_quad(a.active_view);
    frames(&mut a, &ctx, 2);
    let key = a.active_view;
    pick(&mut a, &ctx, "Channels", key);
    let view = a.active_view;
    a.views.toggle_maximized(view).unwrap();
    let pane = Pane::DockTab(the_panel(&a).0);
    a.window_pie.strips.clear();
    frames(&mut a, &ctx, 2);
    assert!(!a.window_pie.strips.contains_key(&pane));
    a.views.toggle_maximized(view).unwrap();
    frames(&mut a, &ctx, 2);
    assert!(a.window_pie.strips.contains_key(&pane));
}
