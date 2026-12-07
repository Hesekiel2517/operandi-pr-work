//! The top bar's zone toggles (#809, zone_toggles.rs): always at the bar's
//! right end, also in the narrowest window with a long Undo label; a click
//! opens and closes its zone, lit while it is open; the tooltip's key
//! includes keys bound to the line; F1 opens the zones' guide page.
use crate::layouts_tests::{SIZE, data_root, frames, launch};
use crate::tests::draw;
use crate::window_layout::zone_toggles::ORDER;
use crate::window_pie::{ZONE, Zone};
use crate::*;

fn app() -> (Operandi, Context) {
    let ctx = Context::default();
    let mut a = launch(&data_root(), &ctx);
    frames(&mut a, &ctx, 2);
    (a, ctx)
}

fn pointer(at: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// The smallest window Operandi allows (Windows and Linux).
const MIN_WINDOW: Vec2 = vec2(640., 480.);

/// Press and release at `at` in a window of `size`, hovering first, as a
/// hand would.
fn click_in(a: &mut Operandi, ctx: &Context, size: Vec2, at: Pos2) {
    draw(a, ctx, size, vec![Event::PointerMoved(at)]);
    draw(a, ctx, size, vec![pointer(at, true)]);
    draw(a, ctx, size, vec![pointer(at, false)]);
    for _ in 0..2 {
        draw(a, ctx, size, vec![]);
    }
}

fn click_at(a: &mut Operandi, ctx: &Context, at: Pos2) {
    click_in(a, ctx, SIZE, at);
}

fn open(a: &Operandi, zone: Zone) -> bool {
    a.zone_pane(zone).is_some()
}

#[test]
fn the_toggles_sit_at_the_top_bars_right_end_in_zone_order() {
    let (a, _ctx) = app();
    let logo = a.layouts.logo_rect.expect("the top bar drew");
    let rects: Vec<Rect> = ORDER.iter().map(|z| a.window_pie.toggles[z]).collect();
    for pair in rects.windows(2) {
        assert!(pair[0].right() <= pair[1].left(), "{rects:?}");
    }
    for r in &rects {
        assert!(r.left() > logo.right());
        assert!(r.right() <= SIZE.x);
        assert!(
            (r.center().y - logo.center().y).abs() < 2.,
            "{r:?} {logo:?}"
        );
    }
    // The last one ends near the window's right edge.
    assert!(SIZE.x - rects[2].right() < 24., "{rects:?}");
}

#[test]
fn a_click_opens_and_closes_each_zone_and_the_toggles_stay() {
    let (mut a, ctx) = app();
    for zone in ORDER {
        let was = open(&a, zone);
        let at = a.window_pie.toggles[&zone].center();
        click_at(&mut a, &ctx, at);
        assert_eq!(open(&a, zone), !was, "{zone:?}");
        assert_eq!(a.line_state(&zone.line()).unwrap().on, !was);
        let at = a.window_pie.toggles[&zone].center();
        click_at(&mut a, &ctx, at);
        assert_eq!(open(&a, zone), was, "{zone:?}");
    }
    // Every zone hidden: the toggles are still drawn, and bring one back.
    for zone in ORDER {
        a.execute(&format!("{} on:false", zone.line()));
    }
    a.window_pie.toggles.clear();
    frames(&mut a, &ctx, 2);
    assert!(ORDER.iter().all(|z| !open(&a, *z)));
    assert_eq!(a.window_pie.toggles.len(), 3);
    let at = a.window_pie.toggles[&Zone::Right].center();
    click_at(&mut a, &ctx, at);
    assert!(open(&a, Zone::Right));
}

#[test]
fn the_toggles_need_no_undo_step() {
    let (mut a, ctx) = app();
    let history = a
        .editor
        .history_eligibility(HistoryAction::Undo)
        .label
        .map(|l| l.to_string());
    let at = a.window_pie.toggles[&Zone::Left].center();
    click_at(&mut a, &ctx, at);
    assert_eq!(
        a.editor
            .history_eligibility(HistoryAction::Undo)
            .label
            .map(|l| l.to_string()),
        history
    );
}

#[test]
fn the_toggles_stay_whole_at_the_smallest_window_with_a_long_undo_label() {
    let (mut a, ctx) = app();
    // Windows and Linux: the menus have their own row, so Save, Undo and
    // Redo share the top bar with the toggles.
    a.menus_in_system_bar = false;
    a.run(Command::NewMesh);
    a.activate(Tool::Box);
    a.run(Command::Preview(Parameters {
        size: DVec3::splat(2.),
        ..Default::default()
    }));
    a.run(Command::Apply);
    let step = a.editor.history.undo.last_mut().expect("an undo step");
    std::sync::Arc::make_mut(step).label =
        "A Very Long Step Name That Would Fill The Whole Top Bar On Its Own".into();
    for _ in 0..3 {
        draw(&mut a, &ctx, MIN_WINDOW, vec![]);
    }
    let rects: Vec<Rect> = ORDER.iter().map(|z| a.window_pie.toggles[z]).collect();
    for r in &rects {
        assert!(r.right() <= MIN_WINDOW.x, "{r:?} off the window");
        assert!(r.left() > a.layouts.logo_rect.unwrap().right(), "{r:?}");
    }
    for pair in rects.windows(2) {
        assert!(pair[0].right() <= pair[1].left(), "{rects:?}");
    }
    // Every toggle still takes its click, the Undo button under nothing.
    for zone in ORDER {
        let was = open(&a, zone);
        let at = a.window_pie.toggles[&zone].center();
        click_in(&mut a, &ctx, MIN_WINDOW, at);
        assert_eq!(open(&a, zone), !was, "{zone:?}");
    }
    assert!(
        a.editor
            .history_eligibility(HistoryAction::Undo)
            .label
            .is_some()
    );
}

#[test]
fn the_tooltip_names_a_key_bound_to_the_zone_line() {
    let (mut a, _ctx) = app();
    let line = Zone::Lower.line();
    assert_eq!(a.zone_key(&line), "");
    a.execute(&format!(
        "operandi.key.bind key:Ctrl+Alt+Shift+L command:{{{line}}}"
    ));
    assert_eq!(
        a.zone_key(&line),
        format!("  [{}] ", input::display_chord("Ctrl+Alt+Shift+L")),
        "{}",
        a.status
    );
    // Only that zone's line, not the others.
    assert_eq!(a.zone_key(&Zone::Left.line()), "");
}

#[test]
fn f1_then_a_toggle_opens_the_zones_guide_page_and_leaves_the_zone() {
    let (mut a, ctx) = app();
    let was = open(&a, Zone::Left);
    a.execute(crate::help_mode::COMMAND);
    assert!(a.help_mode.on, "{}", a.status);
    let at = a.window_pie.toggles[&Zone::Left].center();
    click_at(&mut a, &ctx, at);
    assert_eq!(a.opened_url.take(), Some(crate::help_mode::help_url(ZONE)));
    assert_eq!(open(&a, Zone::Left), was);
    assert!(!a.help_mode.on);
}
