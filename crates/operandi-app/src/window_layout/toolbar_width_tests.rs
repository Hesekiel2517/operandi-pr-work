//! The tool bar's width (Sylvain, 2026-12-02): Open keeps its width when
//! the window is resized, and narrows smoothly down to Compact's single
//! icon width, its rows wrapping and its names shortening on the way.
use crate::tests::draw;
use crate::toolbar_mode::ToolbarMode;
use crate::*;
use operandi_layout::Pane;

const SIZE: Vec2 = vec2(1440., 900.);

fn model() -> (Operandi, Context) {
    let root = crate::layouts_tests::data_root();
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&root, &ctx);
    // A box for the transform tools to work on.
    a.activate(Tool::Box);
    a.run(Command::Preview(Parameters {
        size: DVec3::splat(2.),
        ..Default::default()
    }));
    a.run(Command::Apply);
    a.run(Command::Drop);
    idle(&mut a, &ctx, SIZE);
    (a, ctx)
}

fn idle(a: &mut Operandi, ctx: &Context, size: Vec2) {
    for _ in 0..3 {
        draw(a, ctx, size, vec![]);
    }
}

fn leaf(a: &Operandi, pane: Pane) -> Rect {
    let tiles = &a.views.main.tiles;
    tiles.rect(tiles.find_pane(&pane).unwrap()).unwrap()
}

/// Drag the bar's grip until the bar is `width` wide.
fn drag_to_width(a: &mut Operandi, ctx: &Context, width: f32) {
    let from = a.toolbox_rects["Tool tab strip edge"].center();
    let to = pos2(leaf(a, Pane::Toolbox).left() + width, from.y);
    draw(a, ctx, SIZE, vec![Event::PointerMoved(from)]);
    let press = |at, down| vec![crate::tests::pointer(at, down, Modifiers::NONE)];
    draw(a, ctx, SIZE, press(from, true));
    for step in 1..=10 {
        let at = from.lerp(to, step as f32 / 10.);
        draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    }
    draw(a, ctx, SIZE, press(to, false));
    idle(a, ctx, SIZE);
}

#[test]
fn open_keeps_its_width_when_the_window_is_resized() {
    let (mut a, ctx) = model();
    let bar = leaf(&a, Pane::Toolbox).width();
    let view = leaf(&a, Pane::Viewport(a.active_view)).width();
    for size in [vec2(1100., 900.), vec2(1800., 900.), SIZE] {
        idle(&mut a, &ctx, size);
        let now = leaf(&a, Pane::Toolbox).width();
        assert!((now - bar).abs() < 1., "{size:?}: {now} not {bar}");
    }
    assert!((leaf(&a, Pane::Viewport(a.active_view)).width() - view).abs() < 1.5);
}

#[test]
fn open_narrows_smoothly_down_to_compact() {
    let (mut a, ctx) = model();
    // Well under the old narrowest Open (200 pt): still Open, as wide as
    // dragged, every button inside the bar.
    drag_to_width(&mut a, &ctx, 110.);
    assert_eq!(a.toolbar_mode(), ToolbarMode::Open, "{}", a.status);
    let bar = leaf(&a, Pane::Toolbox);
    assert!((bar.width() - 110.).abs() < 3., "{bar:?}");
    let drawer = a.toolbox_rects[crate::tool_tab_cycle::DRAWER].expand(1.);
    let buttons: Vec<Rect> = a
        .form_rects
        .values()
        .copied()
        .filter(|r| r.top() < drawer.bottom() && r.bottom() > drawer.top())
        .collect();
    assert!(buttons.len() > 5);
    for r in &buttons {
        assert!(
            r.left() >= drawer.left() && r.right() <= drawer.right(),
            "{r:?} outside {drawer:?}"
        );
        // A button is never narrower than one icon.
        assert!(r.width() >= crate::toolbox::cell_height() - 0.5, "{r:?}");
    }
    // Further in, it becomes Compact at Compact's width.
    drag_to_width(&mut a, &ctx, 50.);
    assert_eq!(a.toolbar_mode(), ToolbarMode::Compact);
    let compact = a.compact_bar_width();
    assert!((leaf(&a, Pane::Toolbox).width() - compact).abs() < 1.5);
}

#[test]
fn the_shared_rows_wrap_then_hide() {
    let (mut a, ctx) = model();
    let rects =
        |a: &Operandi| ["Transform", "Move", "Rotate"].map(|k| a.toolbox_rects.get(k).copied());
    let [t, m, r] = rects(&a).map(Option::unwrap);
    assert!(t.top() == m.top() && m.top() == r.top(), "four across");
    drag_to_width(&mut a, &ctx, 120.);
    let [t, m, r] = rects(&a).map(Option::unwrap);
    assert_eq!(t.top(), m.top(), "two to a row");
    assert!(r.top() > t.bottom() - 0.5, "Rotate wraps");
    drag_to_width(&mut a, &ctx, 72.);
    assert_eq!(a.toolbar_mode(), ToolbarMode::Open);
    assert_eq!(rects(&a), [None; 3], "hidden, as in Compact");
}

#[test]
fn a_narrow_open_bar_shows_tool_properties_as_a_popover() {
    let (mut a, ctx) = model();
    a.activate(Tool::Move);
    idle(&mut a, &ctx, SIZE);
    assert!(a.toolbar.popout_rect.is_none(), "below the tools when wide");
    assert!(a.tool_is_active());
    drag_to_width(&mut a, &ctx, crate::toolbar_mode::PROPS_MIN_BAR - 30.);
    assert_eq!(a.toolbar_mode(), ToolbarMode::Open);
    let popout = a.toolbar.popout_rect.expect("Tool Properties pops out");
    assert!(popout.left() >= leaf(&a, Pane::Toolbox).right() - 1.);
}

#[test]
fn open_is_never_dragged_wider_than_its_buttons_need() {
    // Sylvain, 2026-12-02: wider than every button whole (icon, full
    // name, key; each row on one line) only adds empty space.
    let (mut a, ctx) = model();
    let full = a.open_full_width(&ctx);
    assert!(full > crate::toolbar_mode::PROPS_MIN_BAR, "{full}");
    drag_to_width(&mut a, &ctx, full + 300.);
    assert_eq!(a.toolbar_mode(), ToolbarMode::Open);
    let bar = leaf(&a, Pane::Toolbox).width();
    assert!((bar - full).abs() < 1.5, "{bar} not {full}");
    // Narrower than that is still free.
    drag_to_width(&mut a, &ctx, full - 40.);
    let bar = leaf(&a, Pane::Toolbox).width();
    assert!((bar - (full - 40.)).abs() < 3., "{bar}");
}

#[test]
fn collapsed_draws_one_grip() {
    // Sylvain, 2026-12-02: its strip's grip only, not the bar's as well.
    let (mut a, ctx) = model();
    a.execute("operandi.toolbox.mode collapsed");
    idle(&mut a, &ctx, SIZE);
    assert!(a.toolbox_rects.contains_key("Collapsed strip edge"));
    assert!(!a.toolbox_rects.contains_key("Tool bar grip"));
}

#[test]
fn probe_398_tree_shape() {
    use crate::panel_dot::{Dot, Zone};
    use crate::floating::Panel;
    let (mut a, ctx) = model();
    let to = a.compass_point(Dot::ToolProperties, Zone::Edge(operandi_layout::Side::Top));
    a.dots.build_mode = true;
    a.apply_dock_target(Dot::Side(Panel::Properties), crate::panel_dot::DockTarget::Compass(Dot::ToolProperties, Zone::Edge(operandi_layout::Side::Top))).unwrap();
    let _ = to;
    a.dots.build_mode = false;
    idle(&mut a, &ctx, SIZE);
    let tree = &a.views.main;
    let tb = tree.tiles.find_pane(&Pane::Toolbox).unwrap();
    let col = tree.tiles.parent_of(tb).unwrap();
    eprintln!("DBG col {:?}", tree.tiles.get(col));
    for c in tree.tiles.get(col).map(|t| match t { egui_tiles::Tile::Container(c) => c.children().copied().collect::<Vec<_>>(), _ => vec![] }).unwrap_or_default() {
        eprintln!("DBG child {:?}", tree.tiles.get(c));
    }
    eprintln!("DBG bar {}", crate::toolbar_mode::bar_column(tree).is_some());
}
