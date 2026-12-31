//! Kit views in the viewport zones (zone_kit_views.rs): a button on the
//! strip and a row in the panel menu while the kit is on, kept with the
//! zone, in place while the kit is off.
use crate::layouts_tests::{SIZE, data_root, frames, launch};
use crate::tests::{draw, pointer};
use crate::window_layout::{zone_kit_views, zone_menu};
use crate::window_pie::{Content, ZONE, Zone};
use crate::*;
use operandi_core::kit_panel;
use operandi_layout::Pane;
use std::path::Path;

/// Tests that read kits take turns (kit_manager_tests.rs).
fn turn() -> std::sync::MutexGuard<'static, ()> {
    crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// Kit `kit` on, with the views "Proof Picture" and "Proof Layers".
fn put_views(kit: &str) {
    let text = format!(
        "[kit]\nid = \"{kit}\"\nname = \"Proof\"\nversion = \"1.0.0\"\napi_version = 2\n\
         licence = \"MIT\"\nauthors = [\"Tester\"]\ndescription = \"Two views.\"\n\n\
         [permissions]\nfolders = [\"{{temp}}/{kit}\"]\n\n\
         [[view]]\nid = \"picture\"\nlabel = \"Proof Picture\"\nimage = \"{{temp}}/{kit}/a.png\"\n\n\
         [[view]]\nid = \"layers\"\nlabel = \"Proof Layers\"\nimage = \"{{temp}}/{kit}/b.png\"\n"
    );
    let m = operandi_core::kit_manifest::KitManifest::parse(&text).unwrap();
    kit_panel::set_kit_views(kit, "Proof", &m.views);
}

fn start(root: &Path) -> (Operandi, Context) {
    let ctx = Context::default();
    let mut a = launch(root, &ctx);
    frames(&mut a, &ctx, 2);
    (a, ctx)
}

fn view(kit: &str, id: &str) -> Content {
    Content::named(&format!("Kit View {kit}.{id}")).unwrap()
}

fn show(a: &mut Operandi, ctx: &Context, line: &str) {
    a.execute(line);
    frames(a, ctx, 2);
}

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(a, ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
    draw(a, ctx, SIZE, vec![pointer(at, false, Modifiers::NONE)]);
    frames(a, ctx, 2);
}

/// Where `content`'s button is on `pane`'s strip.
fn button_at(a: &Operandi, ctx: &Context, pane: Pane, content: Content) -> Pos2 {
    let strip = a.window_pie.strips[&pane];
    let mut at = None;
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let zone = a.zone_of(&a.views, pane);
            at = zone_kit_views::buttons(ui, zone, strip, strip.right())
                .iter()
                .find(|b| b.content == content)
                .map(|b| b.rect.center());
        });
    });
    at.expect("the strip has its button")
}

#[test]
fn a_click_on_a_kit_views_button_shows_it_in_the_zone() {
    let _turn = turn();
    put_views("zkv_click");
    let (mut a, ctx) = start(&data_root());
    show(&mut a, &ctx, &Zone::Lower.line());
    for id in ["picture", "layers"] {
        let content = view("zkv_click", id);
        let pane = a.zone_pane(Zone::Lower).unwrap();
        let at = button_at(&a, &ctx, pane, content);
        click(&mut a, &ctx, at);
        let pane = a.zone_pane(Zone::Lower).expect("still a zone");
        assert_eq!(Operandi::pane_content(&a.views, pane), Some(content));
        assert!(
            a.line_state(&zone_menu::show_line(Zone::Lower, content))
                .unwrap()
                .on
        );
        assert!(a.views.validate().is_ok());
    }
    // Back to a usual content: nothing of the kit view stays behind.
    show(&mut a, &ctx, &format!("{ZONE} zone:lower show:Schematic"));
    assert!(a.views.missing.is_empty() && a.views.zone_views.is_empty());
    kit_panel::forget_kit_views("zkv_click");
}

#[test]
fn a_zone_keeps_its_kit_view_after_a_restart_and_while_the_kit_is_off() {
    let _turn = turn();
    put_views("zkv_keep");
    let root = data_root();
    let content = view("zkv_keep", "picture");
    let line = zone_menu::show_line(Zone::Left, content);
    let (mut a, ctx) = start(&root);
    let before = a.views.panes().len();
    show(&mut a, &ctx, &line);
    assert_eq!(a.status, "Left Viewport shows Proof Picture");
    // The layout keeps it as a zone, never in its frame.
    let mut saved = a.capture_layout().unwrap().canonical();
    let zone = saved.zones.remove("left").expect("a zone of the layout");
    assert_eq!((zone.open, zone.show.as_str()), (true, content.name()));
    let saved = saved.to_json();
    assert!(!saved.contains("zkv_keep"), "{saved}");
    // Another layout doesn't have it, and coming back brings it back.
    show(&mut a, &ctx, "layout.restore UV");
    assert!(!a.zone_open(Zone::Left));
    show(&mut a, &ctx, "layout.restore Model");
    let pane = a.zone_pane(Zone::Left).expect("back with its layout");
    assert_eq!(Operandi::pane_content(&a.views, pane), Some(content));
    drop(a);
    kit_panel::forget_kit_views("zkv_keep");
    let (mut b, ctx) = start(&root);
    let pane = b.zone_pane(Zone::Left).expect("the zone is back");
    assert_eq!(Operandi::pane_content(&b.views, pane), Some(content));
    assert_eq!(content.label(), "zkv_keep.picture");
    // It closes and opens again with the kit off, but can't be newly picked.
    show(&mut b, &ctx, &Zone::Left.line());
    assert_eq!(b.views.panes().len(), before);
    show(&mut b, &ctx, &Zone::Left.line());
    assert!(b.zone_open(Zone::Left), "{}", b.status);
    show(&mut b, &ctx, &zone_menu::show_line(Zone::Right, content));
    assert!(b.status.contains("is its kit on"), "{}", b.status);
    assert!(!b.zone_open(Zone::Right));
}

#[test]
fn a_view_beside_a_zone_becomes_a_kit_view_and_back_by_its_strip() {
    let _turn = turn();
    put_views("zkv_view");
    let (mut a, ctx) = start(&data_root());
    show(&mut a, &ctx, &Zone::Lower.line());
    let first = a.active_view;
    let pane = a.views.pane_with_key(first).unwrap();
    let content = view("zkv_view", "picture");
    let at = button_at(&a, &ctx, pane, content);
    click(&mut a, &ctx, at);
    let pane = *a
        .views
        .panes()
        .iter()
        .find(|p| matches!(p, Pane::Missing(_)))
        .expect("the view shows the kit view");
    assert_eq!(a.zone_of(&a.views, pane), None);
    // Its strip is still there, and zones still open beside it.
    show(&mut a, &ctx, &Zone::Left.line());
    assert!(a.zone_open(Zone::Left), "{}", a.status);
    let at = button_at(&a, &ctx, pane, Content::View3d);
    click(&mut a, &ctx, at);
    assert!(a.views.missing.is_empty(), "{}", a.status);
    kit_panel::forget_kit_views("zkv_view");
}

#[test]
fn the_content_arrow_of_a_zones_view_keeps_the_zone() {
    let _turn = turn();
    put_views("zkv_arrow");
    let (mut a, ctx) = start(&data_root());
    show(&mut a, &ctx, &format!("{ZONE} zone:right show:{{3D View}}"));
    let kinds = ["Kit View zkv_arrow.layers", "UV View", "3D View"];
    for kind in kinds {
        let key = a.zone_pane(Zone::Right).unwrap().key().unwrap();
        a.set_panel_kind(kind, Some(i64::from(key))).unwrap();
        frames(&mut a, &ctx, 2);
        let pane = a.zone_pane(Zone::Right).expect("still a zone");
        assert_eq!(
            Operandi::pane_content(&a.views, pane),
            Content::named(kind),
            "{kind}"
        );
    }
    kit_panel::forget_kit_views("zkv_arrow");
}

#[test]
fn a_kit_views_name_reads_back_from_the_saved_zones() {
    let content = view("zkv_name", "picture");
    let text = serde_json::to_string(&content).unwrap();
    assert_eq!(serde_json::from_str::<Content>(&text).unwrap(), content);
    assert_eq!(Content::named(content.name()), Some(content));
}

#[test]
fn all_panels_lists_the_kit_views() {
    let _turn = turn();
    put_views("zkv_all");
    let content = view("zkv_all", "layers");
    let listed = zone_menu::all_panels(&[], &zone_kit_views::contents());
    let found: Vec<_> = listed
        .iter()
        .filter(|(_, contents)| contents.contains(&content))
        .map(|(category, _)| *category)
        .collect();
    assert_eq!(found, [crate::panel_registry::Category::Utilities]);
    kit_panel::forget_kit_views("zkv_all");
}

#[test]
fn the_zones_open_and_keep_their_strips_whatever_the_only_view_shows() {
    let _turn = turn();
    put_views("zkv_only");
    for kind in ["Kit View zkv_only.picture", operandi_layout::EMPTY] {
        let (mut a, ctx) = start(&data_root());
        for pane in a.views.panes() {
            if pane.view_key().is_some() && pane.key() != Some(a.active_view) {
                a.views.remove(pane).unwrap();
            }
        }
        a.set_panel_kind(kind, None).unwrap();
        frames(&mut a, &ctx, 2);
        for zone in Zone::BUILD {
            show(&mut a, &ctx, &zone.line());
            assert!(a.zone_open(zone), "{kind} {zone:?}: {}", a.status);
        }
        let pane = a
            .views
            .panes()
            .into_iter()
            .find(|&p| matches!(p, Pane::Missing(_)))
            .unwrap();
        let at = button_at(&a, &ctx, pane, Content::View3d);
        click(&mut a, &ctx, at);
        assert!(a.views.missing.is_empty(), "{kind}: {}", a.status);
        for zone in Zone::BUILD {
            assert!(a.zone_open(zone), "{kind} {zone:?}");
        }
    }
    kit_panel::forget_kit_views("zkv_only");
}

#[test]
fn a_kit_view_splits_and_each_part_shows_what_is_picked() {
    let _turn = turn();
    put_views("zkv_split");
    let kind = "Kit View zkv_split.picture";
    let shown = |a: &Operandi| {
        let kinds = a.views.missing.values();
        kinds.filter(|k| k.as_str() == kind).count()
    };
    let (mut a, ctx) = start(&data_root());
    let key = a.active_view;
    a.split_panel(key, operandi_layout::Side::Right);
    let part = a.active_view;
    assert_ne!(part, key);
    a.set_panel_kind(kind, Some(i64::from(part))).unwrap();
    frames(&mut a, &ctx, 2);
    assert_eq!(shown(&a), 1);
    let part = *a.views.missing.keys().next().unwrap();
    a.split_quad(part);
    frames(&mut a, &ctx, 2);
    assert_eq!(shown(&a), 4, "{}", a.status);
    a.views.validate().unwrap();
    let part = *a.views.missing.keys().last().unwrap();
    a.set_panel_kind("Kit View zkv_split.layers", Some(i64::from(part)))
        .unwrap();
    frames(&mut a, &ctx, 2);
    assert_eq!(shown(&a), 3);
    // The zones still open beside them.
    show(&mut a, &ctx, &Zone::Lower.line());
    assert!(a.zone_open(Zone::Lower), "{}", a.status);
    kit_panel::forget_kit_views("zkv_split");
}
