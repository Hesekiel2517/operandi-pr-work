//! Work Plane Settings as a pinnable popover (Jason, 2026-12-25).
use crate::tests::draw;
use crate::*;

const SIZE: egui::Vec2 = egui::vec2(1600., 1000.);

fn app() -> (Operandi, Context) {
    let mut a = Operandi::empty();
    let ctx = Context::default();
    draw(&mut a, &ctx, SIZE, vec![]);
    (a, ctx)
}

/// Every text drawn and not clipped away, with its place.
fn texts(out: &egui::FullOutput) -> Vec<(String, Pos2)> {
    fn walk(shape: &egui::Shape, into: &mut Vec<(String, Pos2)>) {
        match shape {
            egui::Shape::Text(t) => into.push((t.galley.text().to_owned(), t.pos)),
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, into)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    for s in &out.shapes {
        let from = found.len();
        walk(&s.shape, &mut found);
        let seen = found.split_off(from);
        found.extend(seen.into_iter().filter(|(_, at)| s.clip_rect.contains(*at)));
    }
    found
}

fn press(at: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    draw(a, ctx, SIZE, vec![egui::Event::PointerMoved(at)]);
    draw(a, ctx, SIZE, vec![press(at, true)]);
    draw(a, ctx, SIZE, vec![press(at, false)]);
}

/// Work Plane Opacity is the last row, and nothing needs scrolling to.
#[test]
fn opacity_is_the_last_row_and_in_view() {
    let (mut a, ctx) = app();
    a.open_work_plane_settings(Some(pos2(500., 60.)));
    draw(&mut a, &ctx, SIZE, vec![]);
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    let texts = texts(&out);
    let y = |label: &str| {
        texts
            .iter()
            .find(|(t, _)| t == label)
            .unwrap_or_else(|| panic!("{label} is in the popover"))
            .1
            .y
    };
    let last = y("Work Plane Opacity");
    for label in ["Fixed", "Ground Grid", "Work Plane Axes", "Show Work Plane"] {
        assert!(y(label) < last, "{label} is above the opacity");
    }
    assert!(last < SIZE.y - 20., "in view at {last}");
    // The rows start below the 16-point strip, which drags and pins.
    let top = ctx
        .memory(|m| m.area_rect(egui::Id::new("work-plane-popover")))
        .unwrap()
        .top();
    assert!(y("Fixed") > top + 16., "clear of the strip");
}

/// UIC-62/64: a click outside closes it, unless its circle pinned it; the
/// circle then closes it.
#[test]
fn a_click_outside_closes_it_unless_pinned() {
    let (mut a, ctx) = app();
    let at = pos2(500., 60.);
    let outside = pos2(1200., 700.);
    a.open_work_plane_settings(Some(at));
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(a.work_plane_popover.state.is_some());
    click(&mut a, &ctx, outside);
    assert!(a.work_plane_popover.state.is_none(), "closed");

    a.open_work_plane_settings(Some(at));
    draw(&mut a, &ctx, SIZE, vec![]);
    draw(&mut a, &ctx, SIZE, vec![]);
    let rect = ctx
        .memory(|m| m.area_rect(egui::Id::new("work-plane-popover")))
        .unwrap();
    // The circle: the header strip's right end, inside the frame's margin.
    let margin = f32::from(ctx.style().spacing.menu_margin.right);
    let circle = pos2(rect.right() - margin - 9., rect.top() + margin + 9.);
    click(&mut a, &ctx, circle);
    assert!(a.work_plane_popover.state.unwrap().pinned, "pinned");
    click(&mut a, &ctx, outside);
    assert!(a.work_plane_popover.state.is_some(), "stays open");
    click(&mut a, &ctx, circle);
    assert!(a.work_plane_popover.state.is_none(), "the circle closes it");
}

/// UIC-181: one unpinned popover at a time, whichever opens second.
#[test]
fn it_and_snapping_close_each_other() {
    let (mut a, _) = app();
    a.open_snapping_options();
    a.open_work_plane_settings(None);
    assert!(a.snapping_options.is_none());
    a.open_snapping_options();
    assert!(a.work_plane_popover.state.is_none());
    // The key pressed again closes it.
    a.open_work_plane_settings(None);
    a.open_work_plane_settings(None);
    assert!(a.work_plane_popover.state.is_none());
}

/// UIC-64: a pinned one comes back in the same place next launch; a
/// closed one doesn't.
#[test]
fn a_pinned_one_comes_back_next_launch() {
    let (mut a, ctx) = app();
    a.open_work_plane_settings(Some(pos2(500., 60.)));
    a.work_plane_popover.state.as_mut().unwrap().pinned = true;
    draw(&mut a, &ctx, SIZE, vec![]);
    let mut b = Operandi::empty();
    b.environment = a.environment.clone();
    b.restore_work_plane_settings();
    let state = b.work_plane_popover.state.unwrap();
    assert_eq!((state.at, state.pinned), (pos2(500., 60.), true));

    a.work_plane_popover.state = None;
    draw(&mut a, &ctx, SIZE, vec![]);
    b.restore_work_plane_settings();
    assert!(b.work_plane_popover.state.is_none());
}
