//! Alt+Tab / Alt+Shift+Tab switch tool sets at once (tool_set_cycle.rs).
use crate::tests::draw;
use crate::toolbox::ToolSet;
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

fn app() -> (Operandi, Context) {
    let root = crate::layouts_tests::data_root();
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&root, &ctx);
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx)
}

fn alt_tab(a: &mut Operandi, ctx: &Context, shift: bool) {
    let modifiers = Modifiers {
        alt: true,
        shift,
        ..Modifiers::NONE
    };
    let key = |pressed| Event::Key {
        key: Key::Tab,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    };
    draw(a, ctx, SIZE, vec![key(true), key(false)]);
    draw(a, ctx, SIZE, vec![]);
}

#[test]
fn the_keys_are_alt_tab_and_alt_shift_tab() {
    let (a, _ctx) = app();
    use crate::window_layout::tool_set_cycle::{NEXT, PREVIOUS};
    assert_eq!(a.bindings[NEXT], "Alt+Tab");
    assert_eq!(a.bindings[PREVIOUS], "Alt+Shift+Tab");
}

#[test]
fn alt_tab_shows_the_next_set_at_once_and_wraps() {
    let (mut a, ctx) = app();
    let layout = a.layouts.current.clone();
    assert_eq!(a.layouts.tool_set, ToolSet::Model);
    alt_tab(&mut a, &ctx, false);
    assert_eq!(a.layouts.tool_set, ToolSet::Uv, "no Enter needed");
    alt_tab(&mut a, &ctx, true);
    assert_eq!(
        a.layouts.tool_set,
        ToolSet::Model,
        "Alt+Shift+Tab goes back"
    );
    // From the first, back wraps to the last.
    alt_tab(&mut a, &ctx, true);
    assert_eq!(a.layouts.tool_set, *ToolSet::ALL.last().unwrap());
    // A set change never switches the layout (Jason, 2026-11-23).
    assert_eq!(a.layouts.current, layout);
}

#[test]
fn the_commands_do_the_same() {
    let (mut a, ctx) = app();
    a.execute("Next Tool Set");
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.layouts.tool_set, ToolSet::Uv);
    a.execute("Previous Tool Set");
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.layouts.tool_set, ToolSet::Model);
}
