//! Next / Previous Tool Set keys switch tool sets at once
//! (tool_set_cycle.rs): Alt+Tab on macOS, Ctrl+PageDown elsewhere.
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

/// This platform's Next (or, with `back`, Previous) Tool Set key.
fn cycle_key(a: &mut Operandi, ctx: &Context, back: bool) {
    let (modifiers, key) = if cfg!(target_os = "macos") {
        let modifiers = Modifiers {
            alt: true,
            shift: back,
            ..Modifiers::NONE
        };
        (modifiers, Key::Tab)
    } else {
        let key = if back { Key::PageUp } else { Key::PageDown };
        (Modifiers::CTRL, key)
    };
    let event = |pressed| Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    };
    draw(a, ctx, SIZE, vec![event(true), event(false)]);
    draw(a, ctx, SIZE, vec![]);
}

/// Alt+Tab / Alt+Shift+Tab on macOS; Windows and Linux keep Alt+Tab for
/// their app switcher, so there it is Ctrl+PageDown / Ctrl+PageUp (#430).
#[test]
fn the_keys_are_alt_tab_on_a_mac_and_ctrl_page_keys_elsewhere() {
    use crate::window_layout::tool_set_cycle::{NEXT, PREVIOUS};
    let mac = crate::input::default_bindings_on(true);
    assert_eq!(mac[NEXT], "Alt+Tab");
    assert_eq!(mac[PREVIOUS], "Alt+Shift+Tab");
    let other = crate::input::default_bindings_on(false);
    assert_eq!(other[NEXT], "Ctrl+PageDown");
    assert_eq!(other[PREVIOUS], "Ctrl+PageUp");
    // Free in the rest of the map on both.
    for map in [&mac, &other] {
        for action in [NEXT, PREVIOUS] {
            let clash: Vec<_> = map
                .iter()
                .filter(|(a, c)| a.as_str() != action && **c == map[action])
                .collect();
            assert!(clash.is_empty(), "{action}: {clash:?}");
        }
    }
    // The running app starts with this platform's keys.
    let (a, _ctx) = app();
    assert_eq!(a.bindings[NEXT], crate::input::default_bindings()[NEXT]);
}

#[test]
fn the_key_shows_the_next_set_at_once_and_wraps() {
    let (mut a, ctx) = app();
    let layout = a.layouts.current.clone();
    assert_eq!(a.layouts.tool_set, ToolSet::Model);
    cycle_key(&mut a, &ctx, false);
    assert_eq!(a.layouts.tool_set, ToolSet::Uv, "no Enter needed");
    cycle_key(&mut a, &ctx, true);
    assert_eq!(
        a.layouts.tool_set,
        ToolSet::Model,
        "the Previous key goes back"
    );
    // From the first, back wraps to the last.
    cycle_key(&mut a, &ctx, true);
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
