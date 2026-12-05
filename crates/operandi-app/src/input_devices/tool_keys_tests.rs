//! Keys for one tool (input-map spec G11, IM-04): a key whose scope names
//! a tool works only while that tool is active, and wins there.
use crate::input_devices::key_dispatch::KeyPress;
use crate::tests::{box_app, draw};
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

/// The commands Ctrl+Alt+Shift+K runs with the pointer over the view.
fn k_runs(a: &mut Operandi, ctx: &Context) -> Vec<String> {
    let at = a.viewport_rect.center();
    let _ = draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    let scope = a.key_scope(ctx);
    a.key_event_commands(
        &scope,
        KeyPress {
            key: Key::K,
            modifiers: Modifiers {
                alt: true,
                shift: true,
                ctrl: true,
                ..Modifiers::NONE
            },
            digit: false,
            location: None,
        },
    )
}

#[test]
fn a_tool_key_works_only_while_that_tool_is_active_and_wins_there() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = box_app();
    let _ = draw(&mut a, &ctx, SIZE, vec![]);
    // Anywhere: Freeze. With Move active: Undo.
    a.execute("operandi.key.bind key:Ctrl+Alt+Shift+K command:Freeze");
    a.execute("operandi.key.bind key:Ctrl+Alt+Shift+K command:{Redo} activeTool:move");
    assert!(a.status.contains("with Move active"), "{}", a.status);
    assert_eq!(k_runs(&mut a, &ctx), ["Freeze"], "no tool: the general key");
    a.execute("tool.set TransformMove on");
    assert_eq!(
        a.editor.session.live.as_ref().map(|l| l.tool.label()),
        Some("Move"),
        "{}",
        a.status
    );
    assert_eq!(k_runs(&mut a, &ctx), ["Redo"], "Move active: its key wins");
    a.execute("tool.set TransformMove off");
    a.execute("tool.set TransformRotate on");
    assert_eq!(
        k_runs(&mut a, &ctx),
        ["Freeze"],
        "another tool: the general key"
    );
    a.execute("operandi.key.bind key:Ctrl+Alt+Shift+J command:Redo activeTool:{No Such}");
    assert!(a.status.contains("isn't a tool"), "{}", a.status);
}
