//! The search field in Properties and Preferences (UIC-335).
use crate::tests::{box_app, draw, pointer};
use crate::window_layout::search_field::{GLASS, Place};
use crate::*;
use std::collections::{BTreeMap, BTreeSet};

const SIZE: Vec2 = vec2(1400., 900.);

fn app() -> (Operandi, Context) {
    crate::form::rows::set_folds(BTreeSet::new());
    let mut a = box_app();
    let ctx = Context::default();
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx)
}

fn search(a: &mut Operandi, ctx: &Context, text: &str) {
    a.property_pages.search.text = text.into();
    draw(a, ctx, SIZE, vec![]);
}

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(a, ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
    draw(a, ctx, SIZE, vec![pointer(at, false, Modifiers::NONE)]);
    draw(a, ctx, SIZE, vec![]);
}

fn escape(a: &mut Operandi, ctx: &Context) {
    for pressed in [true, false] {
        let key = Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        draw(a, ctx, SIZE, vec![key]);
    }
}

/// Texts someone could read this frame, with their places: the pages a
/// search draws unseen have a clip nothing is in.
fn readable(a: &mut Operandi, ctx: &Context) -> Vec<(String, Pos2)> {
    let out = draw(a, ctx, SIZE, vec![]);
    out.shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => {
                let rect = t.galley.rect.translate(t.pos.to_vec2());
                s.clip_rect
                    .intersect(rect)
                    .is_positive()
                    .then(|| (t.galley.job.text.clone(), t.pos))
            }
            _ => None,
        })
        .collect()
}

/// The Properties panel's readable texts, left of its tab strip.
fn in_panel(a: &mut Operandi, ctx: &Context) -> Vec<String> {
    let strip = a.properties_tab_rects[0];
    let header = rect_of(a, ctx, "search glass").bottom();
    let mut found = readable(a, ctx);
    // The command line runs under the panel.
    let bottom = SIZE.y - 30.;
    found.retain(|(_, p)| {
        p.x < strip.left() && p.x > strip.left() - 276. && p.y > header && p.y < bottom
    });
    found.sort_by(|a, b| a.1.y.total_cmp(&b.1.y));
    let mut texts: Vec<String> = found.into_iter().map(|(t, _)| t).collect();
    // Bold is drawn twice without a bold face.
    texts.dedup();
    texts
}

fn rects(a: &mut Operandi, ctx: &Context) -> BTreeMap<String, Rect> {
    crate::ui_inventory::take_rects();
    draw(a, ctx, SIZE, vec![]);
    crate::ui_inventory::take_rects().into_iter().collect()
}

fn rect_of(a: &mut Operandi, ctx: &Context, name: &str) -> Rect {
    rects(a, ctx)[name]
}

fn has(texts: &[String], text: &str) -> bool {
    texts.iter().any(|t| t == text)
}

#[test]
fn a_search_shows_matching_rows_of_every_tab_under_their_headings() {
    let (mut a, ctx) = app();
    assert_eq!(a.properties_tab, "Mesh");
    // On the Surface tab, not the one on show.
    search(&mut a, &ctx, "smooth ANGLE");
    let texts = in_panel(&mut a, &ctx);
    assert_eq!(texts[0], "Surface", "{texts:?}");
    assert!(has(&texts, "Smoothing Angle"), "{texts:?}");
    assert!(!has(&texts, "Name") && !has(&texts, "Mesh"), "{texts:?}");
    // One word that no row has empties it.
    search(&mut a, &ctx, "smooth zebra");
    let texts = in_panel(&mut a, &ctx);
    assert_eq!(texts, ["Nothing matches \"smooth zebra\"."]);
    // Cleared, the tab is as it was.
    search(&mut a, &ctx, "");
    let texts = in_panel(&mut a, &ctx);
    assert!(
        has(&texts, "Name") && has(&texts, "Position X"),
        "{texts:?}"
    );
    assert_eq!(a.properties_tab, "Mesh");
}

#[test]
fn a_vector_is_found_whole_and_a_folded_section_too() {
    let (mut a, ctx) = app();
    crate::form::rows::set_folds(["Item Transform".to_owned()].into());
    search(&mut a, &ctx, "position");
    let texts = in_panel(&mut a, &ctx);
    for label in ["Item Transform", "Position X", "Y", "Z"] {
        assert!(has(&texts, label), "{label}: {texts:?}");
    }
    assert!(!has(&texts, "Rotation X"), "{texts:?}");
    assert!(crate::form::rows::is_folded("Item Transform", false));
    crate::form::rows::set_folds(BTreeSet::new());
}

#[test]
fn a_found_row_edits_the_item() {
    let (mut a, ctx) = app();
    let id = a.editor.scene.selection.item.unwrap();
    let x = |a: &Operandi| a.editor.scene.item(id).unwrap().transform.translation;
    let before = x(&a);
    search(&mut a, &ctx, "position");
    let field = a.field_rects["item-translation0"];
    assert!(field.top() > 0., "the found row, on screen: {field:?}");
    click(&mut a, &ctx, field.center());
    draw(&mut a, &ctx, SIZE, vec![Event::Text("2.5".into())]);
    let enter = Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    draw(&mut a, &ctx, SIZE, vec![enter]);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_ne!(x(&a), before);
    assert_eq!(a.property_pages.search.text, "position", "still searching");
}

#[test]
fn a_heading_or_a_tab_ends_the_search_and_shows_that_tab() {
    let (mut a, ctx) = app();
    search(&mut a, &ctx, "smoothing");
    let heading = rect_of(&mut a, &ctx, "find-page/Surface");
    click(&mut a, &ctx, heading.center());
    assert_eq!(a.properties_tab, "Surface");
    assert_eq!(a.property_pages.picked, ["Surface"]);
    assert!(!a.property_pages.search.active());
    // The tab already on show ends it as well.
    search(&mut a, &ctx, "position");
    let index = a.property_tabs().iter().position(|t| *t == "Surface");
    let tab = a.properties_tab_rects[index.unwrap()];
    click(&mut a, &ctx, tab.center());
    assert!(!a.property_pages.search.active());
    assert_eq!(a.properties_tab, "Surface");
}

#[test]
fn escape_in_the_field_clears_the_search() {
    let (mut a, ctx) = app();
    // The glass opens the box, or puts the keyboard in it.
    let glass = rect_of(&mut a, &ctx, "search glass");
    click(&mut a, &ctx, glass.center());
    draw(&mut a, &ctx, SIZE, vec![Event::Text("smooth".into())]);
    assert_eq!(a.property_pages.search.text, "smooth");
    escape(&mut a, &ctx);
    assert_eq!(a.property_pages.search.text, "");
    let texts = in_panel(&mut a, &ctx);
    assert!(has(&texts, "Position X"), "{texts:?}");
}

#[test]
fn every_labelled_row_of_every_tab_is_found_by_its_label() {
    let (mut a, ctx) = app();
    let tabs: Vec<String> = a.property_tabs().iter().map(|t| (*t).to_owned()).collect();
    for tab in tabs {
        a.properties_tab = tab.clone();
        draw(&mut a, &ctx, SIZE, vec![]);
        // Row labels are what a search for the tab's own name lists.
        let plain = in_panel(&mut a, &ctx);
        search(&mut a, &ctx, &tab);
        let found = in_panel(&mut a, &ctx);
        assert!(has(&found, &tab), "{tab} has rows: {found:?}");
        for label in ["Name", "Position X", "Smoothing Angle", "Visible"] {
            // Name shows once, on the first tab that has it (UIC-104).
            if has(&plain, label) && label != "Name" {
                assert!(has(&found, label), "{tab}: {label} in {found:?}");
            }
        }
        search(&mut a, &ctx, "");
    }
}

#[test]
fn a_greyed_row_is_found_greyed() {
    let (mut a, ctx) = app();
    a.open_preferences();
    a.undo_autosave.autosave = false;
    a.preferences_ui.search.text = "time interval".into();
    draw(&mut a, &ctx, SIZE, vec![]);
    let texts: Vec<String> = readable(&mut a, &ctx).into_iter().map(|t| t.0).collect();
    assert!(has(&texts, "Time Interval"), "{texts:?}");
    let before = a.undo_autosave.clone();
    let field = rect_of(&mut a, &ctx, "Time Interval");
    click(&mut a, &ctx, field.center());
    draw(&mut a, &ctx, SIZE, vec![Event::Text("7".into())]);
    escape(&mut a, &ctx);
    assert_eq!(a.undo_autosave, before);
}

#[test]
fn preferences_search_every_page_and_escape_clears_before_it_closes() {
    use crate::settings::preferences::Page;
    let (mut a, ctx) = app();
    a.open_preferences_page(Page::Display);
    a.preferences_ui.search.text = "undo levels".into();
    draw(&mut a, &ctx, SIZE, vec![]);
    let texts: Vec<String> = readable(&mut a, &ctx).into_iter().map(|t| t.0).collect();
    assert!(has(&texts, "Max Undo Levels"), "{texts:?}");
    assert!(!has(&texts, "Work Plane Opacity"), "{texts:?}");
    assert_eq!(a.preferences_ui.page, Page::Display);
    // The heading goes to the page.
    let heading = rect_of(&mut a, &ctx, "find-page/Application");
    click(&mut a, &ctx, heading.center());
    assert_eq!(a.preferences_ui.page, Page::Application);
    assert!(!a.preferences_ui.search.active());

    a.preferences_ui.search.text = "undo".into();
    draw(&mut a, &ctx, SIZE, vec![]);
    escape(&mut a, &ctx);
    assert!(a.show_preferences, "Esc only cleared the search");
    assert!(!a.preferences_ui.search.active());
    escape(&mut a, &ctx);
    assert!(!a.show_preferences);
}

#[test]
fn a_found_preference_is_changed_and_saved() {
    let (mut a, ctx) = app();
    a.open_preferences();
    a.preferences_ui.search.text = "group selection commands".into();
    draw(&mut a, &ctx, SIZE, vec![]);
    let before = a.undo_autosave.group_selection;
    let row = rect_of(&mut a, &ctx, "Group Selection Commands");
    click(&mut a, &ctx, row.left_center() + vec2(8., 0.));
    assert_ne!(a.undo_autosave.group_selection, before);
}

#[test]
fn every_preferences_page_has_rows_a_search_finds() {
    use crate::settings::preferences::Page;
    let (mut a, ctx) = app();
    a.open_preferences();
    for page in Page::ALL {
        a.preferences_ui.search.text = page.title().into();
        draw(&mut a, &ctx, SIZE, vec![]);
        let all = rects(&mut a, &ctx);
        let heading = format!("find-page/{}", page.title());
        assert!(all.contains_key(&heading), "{page:?}");
    }
}

#[test]
fn a_narrow_panel_shows_the_glass_and_a_click_opens_the_box() {
    let ctx = Context::default();
    let mut search = crate::window_layout::search_field::Search::default();
    let line = Rect::from_min_size(pos2(10., 10.), vec2(180., 20.));
    let frame = |search: &mut crate::window_layout::search_field::Search, events: Vec<Event>| {
        let mut place = Place::Glass;
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400., 200.))),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    // The three menus leave 30 points.
                    place = search.place(30.);
                    search.show(ui, "test", line, place, "tip");
                });
            },
        );
        place
    };
    assert_eq!(frame(&mut search, vec![]), Place::Glass);
    let at = line.min + Vec2::splat(GLASS / 2.);
    frame(&mut search, vec![Event::PointerMoved(at)]);
    frame(&mut search, vec![pointer(at, true, Modifiers::NONE)]);
    frame(&mut search, vec![pointer(at, false, Modifiers::NONE)]);
    assert_eq!(frame(&mut search, vec![]), Place::WholeLine);
    // The box has the keyboard already.
    frame(&mut search, vec![Event::Text("blur".into())]);
    assert_eq!(search.text, "blur");
    // Left empty, it goes back to the glass.
    search.text.clear();
    let away = pos2(300., 150.);
    frame(&mut search, vec![Event::PointerMoved(away)]);
    frame(&mut search, vec![pointer(away, true, Modifiers::NONE)]);
    frame(&mut search, vec![pointer(away, false, Modifiers::NONE)]);
    assert_eq!(frame(&mut search, vec![]), Place::Glass);
}
