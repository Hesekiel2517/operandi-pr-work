//! Keys from scripts and Map Command to Key (IM-30, IM-38; G3, G6).
use crate::settings::input_map_editor::Recording;
use crate::tests::draw;
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

fn press(a: &mut Operandi, ctx: &Context, key: Key, modifiers: Modifiers) {
    let at = a.viewport_rect.center();
    let down = Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    let up = Event::Key {
        key,
        physical_key: None,
        pressed: false,
        repeat: false,
        modifiers,
    };
    let _ = draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    let _ = draw(a, ctx, SIZE, vec![Event::PointerMoved(at), down]);
    let _ = draw(a, ctx, SIZE, vec![up]);
}

#[test]
fn bind_query_and_unbind_from_a_script() {
    let mut a = Operandi::empty();
    a.execute("operandi.key.bind key:Ctrl+Alt+Shift+K command:{Add Locator} panel:itemsList");
    assert!(
        a.status
            .starts_with("Control+Alt+Shift+K runs Add Locator (Over the Items list")
            || a.status.contains("runs Add Locator (Over the Items list"),
        "{}",
        a.status
    );
    let saved = input::load_keys(&a.environment.paths().input_map());
    assert!(saved.extras.iter().any(|b| b.chord == "Ctrl+Alt+Shift+K"));
    a.execute("operandi.key.query key:L");
    assert!(a.status.contains("Loop ("), "{}", a.status);
    assert!(
        a.status.contains("Add Locator (Over the Items list"),
        "{}",
        a.status
    );
    a.execute("operandi.key.unbind key:Ctrl+Alt+Shift+K");
    assert!(a.status.ends_with("unbound"), "{}", a.status);
    assert!(
        !a.global_keys
            .extras
            .iter()
            .any(|b| b.chord == "Ctrl+Alt+Shift+K")
    );
    a.execute("operandi.key.unbind key:Ctrl+Alt+Shift+K");
    assert!(a.status.contains("isn't bound"), "{}", a.status);
    // Bad input is refused with a reason.
    a.execute("operandi.key.bind key:Ctrl+Nope command:Undo");
    assert!(a.status.contains("isn't a key"), "{}", a.status);
    a.execute("operandi.key.bind key:Ctrl+Alt+Shift+J command:Loop modes:item");
    assert!(
        a.status.contains("doesn't work in those modes"),
        "{}",
        a.status
    );
}

#[test]
fn unbind_clears_an_input_map_row_too() {
    let mut a = Operandi::empty();
    a.execute("operandi.key.unbind key:W command:Move");
    assert_eq!(a.bindings["Move"], "");
    let saved = input::load_bindings(&a.environment.paths().input_map());
    assert_eq!(saved["Move"], "");
}

#[test]
fn any_command_line_can_have_a_key() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = crate::tests::box_app();
    for _ in 0..2 {
        let _ = draw(&mut a, &ctx, SIZE, vec![]);
    }
    a.execute("operandi.key.bind key:Ctrl+Alt+Shift+K command:operandi.inputMap");
    assert!(!a.show_bindings);
    press(
        &mut a,
        &ctx,
        Key::K,
        Modifiers::CTRL | Modifiers::ALT | Modifiers::SHIFT,
    );
    assert!(a.show_bindings, "{}", a.status);
}

#[test]
fn map_command_to_key_opens_the_add_key_form() {
    let mut a = Operandi::empty();
    a.map_command_to_key("poly.bevel inset:0.1");
    assert!(a.show_bindings);
    let form = a.input_map_ui.adding.as_ref().expect("the Add Key form");
    assert_eq!(form.command, "poly.bevel inset:0.1");
    assert_eq!(a.input_map_ui.recording, Some(Recording::NewKey));
}
