//! #488: a paint tool is dropped like any other tool. Q (the input map's
//! Drop) and Esc over a 3D view turn it off (SC-078, SC-080, UIC-24), and
//! picking another tool replaces it, as for a sculpt brush (SC-93).
use crate::tests::{box_app, draw, key};
use crate::*;
use operandi_core::paint_stroke::PaintTool;

const SIZE: Vec2 = vec2(1440., 1000.);

/// One frame, with the per-frame check `update` runs after drawing.
fn frame(a: &mut Operandi, ctx: &Context, events: Vec<Event>) {
    draw(a, ctx, SIZE, events);
    a.keep_paint_exclusive();
}

/// The box scene with the Paintbrush on and the pointer at `over_view`'s
/// choice of place.
fn painting(over_view: bool) -> (Operandi, Context) {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = box_app();
    frame(&mut a, &ctx, vec![]);
    a.execute("operandi.paint.paintbrush");
    assert_eq!(
        a.painting.brush.tool,
        Some(PaintTool::Paintbrush),
        "{}",
        a.status
    );
    frame(&mut a, &ctx, vec![]);
    let at = if over_view {
        a.viewport_rect.center()
    } else {
        pos2(a.viewport_rect.left() - 40., a.viewport_rect.center().y)
    };
    frame(&mut a, &ctx, vec![Event::PointerMoved(at)]);
    (a, ctx)
}

fn tap(a: &mut Operandi, ctx: &Context, k: Key) {
    frame(a, ctx, vec![key(k)]);
    frame(a, ctx, vec![]);
}

#[test]
fn q_drops_the_paint_tool_wherever_the_pointer_is() {
    for over_view in [true, false] {
        let (mut a, ctx) = painting(over_view);
        tap(&mut a, &ctx, Key::Q);
        assert_eq!(
            a.painting.brush.tool, None,
            "Q drops the Paintbrush (over the view: {over_view}): {}",
            a.status
        );
    }
}

#[test]
fn escape_over_the_view_drops_the_paint_tool() {
    let (mut a, ctx) = painting(true);
    tap(&mut a, &ctx, Key::Escape);
    assert_eq!(a.painting.brush.tool, None, "{}", a.status);
}

#[test]
fn another_tool_replaces_the_paint_tool() {
    let (mut a, ctx) = painting(true);
    a.execute("tool.set xfrm.shear on");
    frame(&mut a, &ctx, vec![]);
    assert!(
        a.editor.session.has_active_task(),
        "Shear is on: {}",
        a.status
    );
    assert_eq!(
        a.painting.brush.tool, None,
        "the Paintbrush gave way to Shear"
    );
}

/// The issue's steps: the Paint layout turns the Paintbrush on, and Q
/// still drops it.
#[test]
fn q_drops_the_paintbrush_the_paint_layout_turned_on() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = box_app();
    frame(&mut a, &ctx, vec![]);
    a.execute("operandi.paint.layout");
    frame(&mut a, &ctx, vec![]);
    assert_eq!(
        a.painting.brush.tool,
        Some(PaintTool::Paintbrush),
        "{}",
        a.status
    );
    let centre = a.viewport_rect.center();
    frame(&mut a, &ctx, vec![Event::PointerMoved(centre)]);
    tap(&mut a, &ctx, Key::Q);
    assert_eq!(a.painting.brush.tool, None, "{}", a.status);
}
