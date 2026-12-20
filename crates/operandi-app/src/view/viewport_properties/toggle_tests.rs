//! `operandi.view3d.toggle` and the Toggle Orbit Selected action
//! (orbit-selected-toggle spec, OST-01..06).
use super::*;
use crate::tests::{box_app, draw};

const SIZE: Vec2 = vec2(1440., 900.);

/// The panel's Orbit Selected row and the setting it reads agree.
fn orbit_selected(a: &Operandi) -> bool {
    let panel = row_value_for_tests(a, key::ORBIT_SELECTED);
    assert_eq!(panel, a.display.settings.drawing.orbit_selected);
    panel
}

/// OST-03/04/06: two flips come back to the start value, the panel row
/// shows each new value, and the status line says it.
#[test]
fn toggle_twice_returns_orbit_selected_to_where_it_started() {
    let mut a = box_app();
    let start = orbit_selected(&a);
    a.execute(TOGGLE_ORBIT_SELECTED_LINE);
    assert_eq!(orbit_selected(&a), !start);
    let word = |on: bool| if on { "On" } else { "Off" };
    assert_eq!(a.status, format!("Orbit Selected: {}", word(!start)));
    a.execute(TOGGLE_ORBIT_SELECTED_LINE);
    assert_eq!(orbit_selected(&a), start);
    assert_eq!(a.status, format!("Orbit Selected: {}", word(start)));
}

/// OST-01: the Input Map action flips it the same way, typed or run.
#[test]
fn the_toggle_orbit_selected_action_flips_it() {
    let mut a = box_app();
    let start = orbit_selected(&a);
    a.execute(TOGGLE_ORBIT_SELECTED);
    assert_eq!(orbit_selected(&a), !start);
    a.execute(TOGGLE_ORBIT_SELECTED);
    assert_eq!(orbit_selected(&a), start);
}

/// OST-02: listed in the Input Map with no factory key.
#[test]
fn the_action_is_listed_without_a_factory_key() {
    let a = box_app();
    assert!(
        a.input_map_actions()
            .iter()
            .any(|n| n == TOGGLE_ORBIT_SELECTED)
    );
    assert_eq!(
        input::ACTIONS
            .iter()
            .find(|(n, _)| *n == TOGGLE_ORBIT_SELECTED)
            .map(|(_, k)| *k),
        Some("")
    );
}

/// OST-02: bound to a key, pressing it over the view flips the setting.
#[test]
fn a_key_bound_to_the_action_flips_it() {
    let mut a = box_app();
    let ctx = Context::default();
    assert!(!a.bindings.values().any(|k| k == "F12"), "F12 is taken");
    a.bindings
        .insert(TOGGLE_ORBIT_SELECTED.into(), "F12".into());
    draw(&mut a, &ctx, SIZE, vec![]);
    let start = orbit_selected(&a);
    let f12 = |pressed| Event::Key {
        key: Key::F12,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    let over = a.viewport_rect.center();
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(over), f12(true), f12(false)],
    );
    assert_eq!(orbit_selected(&a), !start);
}

/// OST-03: any on/off row by its view3d name; a row that isn't on/off
/// (Point Size, and Show Grid, a three-way choice) or an unknown name
/// says why and changes nothing.
#[test]
fn toggle_flips_any_on_off_row_and_refuses_the_rest() {
    let mut a = box_app();
    let lights = a.display.settings.drawing.lights;
    a.execute("operandi.view3d.toggle setting:showLights");
    assert_eq!(a.display.settings.drawing.lights, !lights);
    assert_eq!(row_value_for_tests(&a, key::LIGHTS), !lights);
    assert_eq!(
        a.status,
        format!("Show Lights: {}", if lights { "Off" } else { "On" })
    );
    // An Operandi-named row answers to its last part too.
    let plane = row_value_for_tests(&a, key::SYMMETRY_PLANE);
    a.execute("operandi.view3d.toggle setting:showSymmetryPlane");
    assert_eq!(row_value_for_tests(&a, key::SYMMETRY_PLANE), !plane);

    let before = a.display.settings;
    for name in ["pointSize", "showGrid"] {
        a.execute(&format!("operandi.view3d.toggle setting:{name}"));
        assert!(a.status.contains("isn't an on/off setting"), "{}", a.status);
    }
    a.execute("operandi.view3d.toggle setting:noSuchThing");
    assert!(
        a.status.starts_with("No Viewport Properties setting"),
        "{}",
        a.status
    );
    a.execute("operandi.view3d.toggle");
    assert!(
        a.status.starts_with("Use operandi.view3d.toggle"),
        "{}",
        a.status
    );
    assert_eq!(a.display.settings, before);
}

/// OST-05: like the check box, the flip is not an undo step.
#[test]
fn the_toggle_is_not_an_undo_step() {
    let mut a = box_app();
    let start = orbit_selected(&a);
    a.execute(TOGGLE_ORBIT_SELECTED_LINE);
    a.execute("Undo");
    assert_eq!(orbit_selected(&a), !start);
}
