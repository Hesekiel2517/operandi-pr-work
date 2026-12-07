//! The top bar's zone toggles (#809, zone_toggles.rs): always at the bar's
//! right end, a click opens and closes its zone, lit while it is open.
use crate::layouts_tests::{SIZE, data_root, frames, launch};
use crate::tests::draw;
use crate::window_layout::zone_toggles::ORDER;
use crate::window_pie::Zone;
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

/// Press and release at `at`, hovering first, as a hand would.
fn click_at(a: &mut Operandi, ctx: &Context, at: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(a, ctx, SIZE, vec![pointer(at, true)]);
    draw(a, ctx, SIZE, vec![pointer(at, false)]);
    frames(a, ctx, 2);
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
