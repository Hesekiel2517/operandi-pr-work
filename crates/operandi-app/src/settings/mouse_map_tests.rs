//! A mouse map of your own for the views (G8, IM-11).
use crate::input::NavigationKind;
use crate::preferences::{InputPreferences, NavigationPreset};
use crate::settings::mouse_map::{Button, MouseChord, MouseMap};
use eframe::egui::{Modifiers, PointerButton};

fn mods(alt: bool, shift: bool, ctrl: bool) -> Modifiers {
    Modifiers {
        alt,
        shift,
        ctrl,
        ..Modifiers::NONE
    }
}

/// Every button and modifier combination.
fn every_press() -> Vec<(PointerButton, Modifiers)> {
    let mut out = vec![];
    for button in [
        PointerButton::Primary,
        PointerButton::Middle,
        PointerButton::Secondary,
    ] {
        for bits in 0..8u8 {
            out.push((button, mods(bits & 4 != 0, bits & 1 != 0, bits & 2 != 0)));
        }
    }
    out
}

#[test]
fn custom_starts_as_the_preset_in_use() {
    // A custom chord is exact (no extra modifiers), so it starts what the
    // preset starts, and every action the preset has keeps a chord.
    for preset in NavigationPreset::ALL {
        let custom = preset.as_custom();
        assert!(matches!(custom, NavigationPreset::Custom(_)), "{preset:?}");
        let mut reached = vec![];
        for (button, m) in every_press() {
            if let Some(kind) = custom.navigation(button, m) {
                assert_eq!(
                    preset.navigation(button, m),
                    Some(kind),
                    "{preset:?} {button:?} {m:?}"
                );
                reached.push(kind);
            }
        }
        for (button, m) in every_press() {
            if let Some(kind) = preset.navigation(button, m) {
                assert!(reached.contains(&kind), "{preset:?} lost {kind:?}");
            }
        }
    }
}

#[test]
fn a_custom_chord_starts_its_action_with_exactly_its_modifiers() {
    let mut map = MouseMap::default();
    map.0[0] = Some(MouseChord {
        button: Button::Right,
        shift: false,
        ctrl: true,
        alt: false,
    });
    let preset = NavigationPreset::Custom(map);
    assert_eq!(
        preset.navigation(PointerButton::Secondary, mods(false, false, true)),
        Some(NavigationKind::Orbit)
    );
    // Command counts as Ctrl (NAV-06).
    let cmd = Modifiers {
        mac_cmd: true,
        command: true,
        ..Modifiers::NONE
    };
    assert_eq!(
        preset.navigation(PointerButton::Secondary, cmd),
        Some(NavigationKind::Orbit)
    );
    assert_eq!(
        preset.navigation(PointerButton::Secondary, mods(false, true, true)),
        None
    );
    assert_eq!(
        preset.navigation(PointerButton::Primary, mods(false, false, true)),
        None
    );
    assert_eq!(preset.chords(), [("Orbit", "Ctrl + Right drag".to_owned())]);
}

#[test]
fn a_plain_left_click_is_never_a_navigation_and_shared_chords_are_named() {
    let plain_left = MouseChord {
        button: Button::Left,
        shift: false,
        ctrl: false,
        alt: false,
    };
    let map = MouseMap([
        Some(plain_left),
        Some(plain_left),
        None,
        None,
        None,
        None,
        None,
    ]);
    assert_eq!(
        map.navigation(PointerButton::Primary, Modifiers::NONE),
        None
    );
    assert_eq!(map.clashes(), [("Orbit", "Pan")]);
}

#[test]
fn a_custom_map_saves_and_loads_with_the_input_preferences() {
    let mut prefs = InputPreferences::default();
    prefs.navigation = NavigationPreset::Maya.as_custom();
    let text = serde_json::to_string(&prefs).unwrap();
    let back: InputPreferences = serde_json::from_str(&text).unwrap();
    assert_eq!(back, prefs);
    // Files from before keep loading.
    let old = serde_json::to_string(&InputPreferences::default()).unwrap();
    assert!(old.contains("\"Operandi\""), "{old}");
    let back: InputPreferences = serde_json::from_str(&old).unwrap();
    assert_eq!(back.navigation, NavigationPreset::Operandi);
}
