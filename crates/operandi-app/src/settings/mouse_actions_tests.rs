//! Mouse actions for the 3D views (G8, IM-11; mouse_actions.rs).
use crate::input::GestureKind;
use crate::preferences::{InputPreferences, NavigationPreset};
use crate::settings::mouse_actions::{ACTIONS, MouseActions, Remap};
use crate::settings::mouse_map::{Button, MouseChord};
use crate::tests::{box_app, draw};
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);
const NAV: NavigationPreset = NavigationPreset::Operandi;

fn index(name: &str) -> usize {
    ACTIONS.iter().position(|a| a.name == name).unwrap()
}

fn chord(button: Button, shift: bool, ctrl: bool, alt: bool) -> MouseChord {
    MouseChord {
        button,
        shift,
        ctrl,
        alt,
    }
}

fn mods(shift: bool, ctrl: bool) -> Modifiers {
    Modifiers {
        shift,
        ctrl,
        command: ctrl && !cfg!(target_os = "macos"),
        ..Modifiers::NONE
    }
}

fn presses() -> Vec<(PointerButton, Modifiers)> {
    let mut out = vec![];
    for button in [
        PointerButton::Primary,
        PointerButton::Middle,
        PointerButton::Secondary,
    ] {
        for bits in 0..8u8 {
            let mut m = mods(bits & 1 != 0, bits & 2 != 0);
            m.alt = bits & 4 != 0;
            out.push((button, m));
        }
    }
    out
}

#[test]
fn the_factory_map_changes_no_press() {
    let map = MouseActions::default();
    for tool_live in [false, true] {
        for (button, m) in presses() {
            assert_eq!(
                map.remap(NAV, tool_live, button, m),
                Remap::Keep,
                "{button:?} {m:?}"
            );
        }
    }
}

#[test]
fn a_moved_selection_action_starts_from_its_new_chord_only() {
    let mut map = MouseActions::default();
    map.set(index("Lasso"), Some(chord(Button::Left, true, true, false)));
    // Ctrl+Shift+Left now lassos: it reaches the view as a plain right press.
    assert_eq!(
        map.remap(NAV, false, PointerButton::Primary, mods(true, true)),
        Remap::To(PointerButton::Secondary, Modifiers::NONE)
    );
    // The old chord does nothing (IM-23)...
    assert_eq!(
        map.remap(NAV, false, PointerButton::Secondary, Modifiers::NONE),
        Remap::Drop
    );
    // ...and the other actions are untouched.
    assert_eq!(
        map.remap(NAV, false, PointerButton::Secondary, mods(true, false)),
        Remap::Keep
    );
    assert_eq!(
        map.remap(NAV, false, PointerButton::Primary, mods(true, false)),
        Remap::Keep
    );
    // With a tool live, the Tool table decides: right still drives it.
    assert_eq!(
        map.remap(NAV, true, PointerButton::Secondary, Modifiers::NONE),
        Remap::Keep
    );
}

#[test]
fn a_tool_action_passes_the_other_modifiers_through() {
    let mut map = MouseActions::default();
    map.set(
        index("Tool: Alternate"),
        Some(chord(Button::Left, true, false, false)),
    );
    // Shift+Left is the tool's right button; Ctrl held with it still
    // reaches the tool.
    assert_eq!(
        map.remap(NAV, true, PointerButton::Primary, mods(true, true)),
        Remap::To(PointerButton::Secondary, mods(false, true))
    );
    // Plain left stays the tool's main button, with its modifiers.
    assert_eq!(
        map.remap(NAV, true, PointerButton::Primary, mods(false, true)),
        Remap::Keep
    );
    assert_eq!(
        map.remap(NAV, true, PointerButton::Secondary, Modifiers::NONE),
        Remap::Drop
    );
}

#[test]
fn navigation_and_mac_cmd_presses_are_never_translated() {
    let mut map = MouseActions::default();
    map.set(
        index("Select"),
        Some(chord(Button::Left, false, false, true)),
    );
    let alt = Modifiers {
        alt: true,
        ..Modifiers::NONE
    };
    // Alt+Left orbits in the Operandi preset.
    assert_eq!(
        map.remap(NAV, false, PointerButton::Primary, alt),
        Remap::Keep
    );
    assert!(
        map.clashes(NAV).iter().any(|c| c.contains("navigates")),
        "{:?}",
        map.clashes(NAV)
    );
    let cmd = Modifiers {
        mac_cmd: true,
        command: true,
        ..Modifiers::NONE
    };
    assert_eq!(
        map.remap(NAV, false, PointerButton::Primary, cmd),
        Remap::Keep
    );
}

#[test]
fn a_shared_chord_warns_and_the_first_listed_wins() {
    let mut map = MouseActions::default();
    map.set(
        index("Lasso Through"),
        Some(chord(Button::Right, false, false, false)),
    );
    let clashes = map.clashes(NAV);
    assert!(
        clashes
            .iter()
            .any(|c| c.starts_with("Lasso and Lasso Through")),
        "{clashes:?}"
    );
    assert_eq!(
        map.remap(NAV, false, PointerButton::Secondary, Modifiers::NONE),
        Remap::Keep,
        "Lasso wins, so the right press stays a right press"
    );
}

#[test]
fn the_factory_chord_is_the_default_and_none_unmaps() {
    let mut map = MouseActions::default();
    let i = index("Add to Selection");
    map.set(i, Some(chord(Button::Middle, false, false, true)));
    map.set(i, Some(ACTIONS[i].default));
    assert!(map.is_default());
    map.set(i, None);
    assert_eq!(map.chord(i), None);
    assert_eq!(
        map.remap(NAV, false, PointerButton::Primary, mods(true, false)),
        Remap::Drop
    );
}

#[test]
fn input_preferences_round_trip_and_old_files_load_the_factory_map() {
    let mut prefs = InputPreferences::default();
    prefs.mouse_actions.set(
        index("Lasso"),
        Some(chord(Button::Middle, true, true, false)),
    );
    let text = serde_json::to_string(&prefs).unwrap();
    let back: InputPreferences = serde_json::from_str(&text).unwrap();
    assert_eq!(back, prefs);
    let mut old: serde_json::Value = serde_json::to_value(InputPreferences::default()).unwrap();
    old.as_object_mut().unwrap().remove("mouse_actions");
    let old: InputPreferences = serde_json::from_value(old).unwrap();
    assert!(old.mouse_actions.is_default());
}

#[test]
fn pref_value_sets_each_part_of_an_action() {
    let mut a = Operandi::empty();
    a.execute("pref.value input.mouse_actions.lasso.button Left");
    a.execute("pref.value input.mouse_actions.lasso.shift true");
    a.execute("pref.value input.mouse_actions.lasso_through.button None");
    let map = a.input_preferences.mouse_actions;
    assert_eq!(
        map.chord(index("Lasso")),
        Some(chord(Button::Left, true, false, false)),
        "{}",
        a.status
    );
    assert_eq!(map.chord(index("Lasso Through")), None);
}

#[test]
fn a_release_follows_its_press_in_every_view_of_the_frame() {
    let mut map = MouseActions::default();
    map.set(index("Lasso"), Some(chord(Button::Left, true, true, false)));
    let pos = pos2(10., 10.);
    let event = |pressed, modifiers| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers,
    };
    let run = |pass, events: Vec<Event>| {
        let mut events = events;
        map.apply(NAV, false, pass, |_| true, &mut events);
        events
    };
    let pressed = run(1, vec![event(true, mods(true, true))]);
    assert!(matches!(
        pressed[..],
        [Event::PointerButton {
            button: PointerButton::Secondary,
            pressed: true,
            ..
        }]
    ));
    // Two views drawn in the release's frame both see a right release.
    for _ in 0..2 {
        let released = run(2, vec![event(false, Modifiers::NONE)]);
        assert!(
            matches!(
                released[..],
                [Event::PointerButton {
                    button: PointerButton::Secondary,
                    pressed: false,
                    ..
                }]
            ),
            "{released:?}"
        );
    }
    // The next frame's plain left press and release are untouched.
    let next = run(
        3,
        vec![event(true, Modifiers::NONE), event(false, Modifiers::NONE)],
    );
    assert!(next.iter().all(|e| matches!(
        e,
        Event::PointerButton {
            button: PointerButton::Primary,
            ..
        }
    )));
}

fn press_and_move(a: &mut Operandi, ctx: &Context, at: Pos2, button: PointerButton, m: Modifiers) {
    let held = |a: &mut Operandi, events| crate::tests::draw_held(a, ctx, SIZE, events, m);
    held(a, vec![Event::PointerMoved(at)]);
    held(
        a,
        vec![Event::PointerButton {
            pos: at,
            button,
            pressed: true,
            modifiers: m,
        }],
    );
    held(a, vec![Event::PointerMoved(at + vec2(40., 30.))]);
}

fn release(a: &mut Operandi, ctx: &Context, at: Pos2, button: PointerButton, m: Modifiers) {
    crate::tests::draw_held(
        a,
        ctx,
        SIZE,
        vec![Event::PointerButton {
            pos: at,
            button,
            pressed: false,
            modifiers: m,
        }],
        m,
    );
    draw(a, ctx, SIZE, vec![]);
}

fn setup() -> (Operandi, Context) {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = box_app();
    draw(&mut a, &ctx, SIZE, vec![]);
    (a, ctx)
}

#[test]
fn a_lasso_moved_to_ctrl_shift_left_lassos_in_the_view() {
    let (mut a, ctx) = setup();
    a.input_preferences
        .mouse_actions
        .set(index("Lasso"), Some(chord(Button::Left, true, true, false)));
    let at = a.viewport_rect.left_top() + vec2(60., 60.);
    let m = mods(true, true);
    press_and_move(&mut a, &ctx, at, PointerButton::Primary, m);
    assert!(
        matches!(
            a.navigation.as_ref().map(|g| &g.kind),
            Some(GestureKind::Lasso(_, false))
        ),
        "{}",
        a.status
    );
    release(&mut a, &ctx, at + vec2(40., 30.), PointerButton::Primary, m);
    assert!(
        a.navigation.is_none(),
        "the lasso ended on the left release"
    );
    // The right button no longer lassos.
    press_and_move(&mut a, &ctx, at, PointerButton::Secondary, Modifiers::NONE);
    assert!(a.navigation.is_none());
    release(&mut a, &ctx, at, PointerButton::Secondary, Modifiers::NONE);
}

#[test]
fn a_tool_middle_moved_to_shift_left_copies_the_drawn_cube() {
    let (mut a, ctx) = setup();
    a.activate(Tool::Box);
    let first = Parameters {
        position: glam::DVec3::new(3., 0., 0.),
        size: glam::DVec3::new(1., 0.5, 2.),
        ..a.editor.session.live.as_ref().unwrap().params.clone()
    };
    a.run(Command::Preview(first.clone()));
    draw(&mut a, &ctx, SIZE, vec![]);
    a.input_preferences.mouse_actions.set(
        index("Tool: Middle"),
        Some(chord(Button::Left, true, false, false)),
    );
    let at = a.viewport_rect.center() + vec2(-150., 60.);
    let m = mods(true, false);
    let held = |a: &mut Operandi, events| crate::tests::draw_held(a, &ctx, SIZE, events, m);
    held(&mut a, vec![Event::PointerMoved(at)]);
    for pressed in [true, false] {
        held(
            &mut a,
            vec![Event::PointerButton {
                pos: at,
                button: PointerButton::Primary,
                pressed,
                modifiers: m,
            }],
        );
    }
    draw(&mut a, &ctx, SIZE, vec![]);
    let live = a.editor.session.live.as_ref().expect("the copy is live");
    assert_eq!(
        live.params.size, first.size,
        "a copy, as a middle click makes"
    );
    assert_ne!(
        live.params.position, first.position,
        "placed at the pointer"
    );
}
