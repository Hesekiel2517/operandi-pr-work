//! Dragging the tool tabs along the strip reorders them (TMB-41, #208).
use crate::tests::{draw, pointer};
use crate::toolbox::Category;
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

fn model() -> (Operandi, Context) {
    let root = crate::layouts_tests::data_root();
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&root, &ctx);
    idle(&mut a, &ctx);
    (a, ctx)
}

fn idle(a: &mut Operandi, ctx: &Context) {
    for _ in 0..3 {
        draw(a, ctx, SIZE, vec![]);
    }
}

fn tab(a: &Operandi, label: &str) -> Rect {
    a.toolbox_rects[&format!("Category {label}")]
}

fn drag(a: &mut Operandi, ctx: &Context, from: Pos2, to: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(a, ctx, SIZE, vec![pointer(from, true, Modifiers::NONE)]);
    for step in 1..=8 {
        let at = from.lerp(to, step as f32 / 8.);
        draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    }
    draw(a, ctx, SIZE, vec![pointer(to, false, Modifiers::NONE)]);
    idle(a, ctx);
}

#[test]
fn dragging_a_tab_moves_it_and_the_order_is_kept() {
    let (mut a, ctx) = model();
    assert_eq!(a.ordered_tabs()[0], Category::Create);
    let shown = a.category;
    // Curve, the last tab, dropped above Create.
    let from = tab(&a, "Curve").center();
    let to = pos2(from.x, tab(&a, "Create").top() + 2.);
    drag(&mut a, &ctx, from, to);
    let order = a.ordered_tabs();
    assert_eq!(order[0], Category::Curve, "{order:?}");
    assert_eq!(order[1], Category::Create);
    assert!(
        tab(&a, "Curve").top() < tab(&a, "Create").top(),
        "drawn first"
    );
    assert_eq!(a.category, shown, "a drag doesn't open the tab");
    // Kept, app-wide, by set.
    assert_eq!(a.layouts.tab_order["Model"][0], "Curve");
    // Ctrl+Tab follows the strip's order: Curve is now before Create.
    a.category = Category::Curve;
    assert!(a.step_tool_tab(None, 1));
    assert_eq!(a.category, Category::Create);
    // Reset Tab Order: built-in again, nothing kept.
    a.reset_tool_tab_order();
    idle(&mut a, &ctx);
    assert_eq!(a.ordered_tabs()[0], Category::Create);
    assert!(!a.layouts.tab_order.contains_key("Model"));
}

/// Sylvain, 2026-12-03: only upward moves worked; the tabs below the
/// dragged one weren't drawn yet when the drop was worked out.
#[test]
fn a_tab_dragged_down_moves_down() {
    let (mut a, ctx) = model();
    let from = tab(&a, "Create").center();
    let to = pos2(from.x, tab(&a, "Edit").bottom() - 2.);
    drag(&mut a, &ctx, from, to);
    let order = a.ordered_tabs();
    let at = |c| order.iter().position(|&t| t == c).unwrap();
    assert!(at(Category::Create) > at(Category::Duplicate), "{order:?}");
    assert_eq!(order[0], Category::Select);
}

#[test]
fn a_click_still_opens_a_tab() {
    let (mut a, ctx) = model();
    let at = tab(&a, "Edge").center();
    drag(&mut a, &ctx, at, at + vec2(0., 2.));
    assert_eq!(a.category, Category::Edge);
    assert_eq!(a.ordered_tabs()[0], Category::Create, "no reorder");
    assert!(a.layouts.tab_order.is_empty());
}
