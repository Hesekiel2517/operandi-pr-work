//! #83: dragging a dock split's resize line next to a 3D view resizes the
//! panels and never reaches the active tool (UIC-71).
use crate::tests::{draw, pointer};
use crate::*;
use operandi_layout::Pane;

const SIZE: Vec2 = vec2(1440., 900.);

fn setup() -> (Operandi, Context) {
    let root = crate::layouts_tests::data_root();
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&root, &ctx);
    a.execute("layout.restore Model");
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    assert!(a.layouts.mixed_dock, "the factory layout is a dock tree");
    (a, ctx)
}

/// A point on the line between the 3D view and the right-hand panels, at
/// mid height: 3 points inside the view, where the line's grab still
/// reaches. (The toolbox column's line no longer drags: the tab strip's
/// edge sizes the tool bar, Jason 2026-11-29.)
fn line(a: &Operandi) -> Pos2 {
    let tree = &a.views.main;
    let items = tree
        .tiles
        .find_pane(&Pane::Items)
        .and_then(|id| tree.tiles.rect(id))
        .expect("the Items list is docked");
    let view = a.viewport_rect;
    assert!(items.left() - view.right() < 3., "{items:?} {view:?}");
    pos2(view.right() - 3., view.center().y)
}

/// Hover, press, drag `dx` over two frames, release.
fn drag(a: &mut Operandi, ctx: &Context, from: Pos2, dx: f32) {
    let to = from + vec2(dx, 0.);
    let mid = from + vec2(dx / 2., 0.);
    for events in [
        vec![Event::PointerMoved(from)],
        vec![pointer(from, true, Modifiers::NONE)],
        vec![Event::PointerMoved(mid)],
        vec![Event::PointerMoved(to)],
        vec![pointer(to, false, Modifiers::NONE)],
        vec![],
    ] {
        draw(a, ctx, SIZE, events);
    }
}

#[test]
fn dragging_a_pane_border_both_ways_never_runs_the_tool() {
    let (mut a, ctx) = setup();
    a.activate(Tool::Box);
    draw(&mut a, &ctx, SIZE, vec![]);
    let before = a.editor.scene.clone();
    let right = a.viewport_rect.right();
    // The issue's steps: one way first, then (tool active) back.
    let at = line(&a);
    drag(&mut a, &ctx, at, -60.);
    assert_eq!(a.editor.scene, before, "the drag left made nothing");
    assert!(
        a.viewport_rect.right() < right - 30.,
        "the border moved left"
    );
    let narrower = a.viewport_rect.right();
    let at = line(&a);
    drag(&mut a, &ctx, at, 60.);
    assert_eq!(a.editor.scene, before, "the drag right made nothing");
    assert!(
        a.viewport_rect.right() > narrower + 30.,
        "the border moved right"
    );
    assert!(
        a.editor
            .session
            .live
            .as_ref()
            .is_some_and(|l| l.tool == Tool::Box),
        "the tool stays"
    );
}

#[test]
fn a_drag_inside_the_view_still_runs_the_tool() {
    let (mut a, ctx) = setup();
    a.activate(Tool::Box);
    draw(&mut a, &ctx, SIZE, vec![]);
    let before = a.editor.scene.clone();
    let at = a.viewport_rect.center();
    drag(&mut a, &ctx, at, 60.);
    assert_ne!(a.editor.scene, before, "Box drew a box");
}
