//! Custom modifier keys (G13, IM-06): chords that name a designated key
//! fire only while it's held, and the key on its own runs nothing.
use crate::input_devices::custom_modifiers::{self, held, note_events, set_designated};
use crate::input_devices::input;
use crate::input_devices::keymap_file::{self, Keys};
use eframe::egui::{Event, Key, Modifiers};

fn key(key: Key, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

/// Reset this thread's state to `names` designated, none held.
fn designate(names: &[&str]) {
    set_designated(&[]);
    set_designated(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>());
}

#[test]
fn a_chord_naming_a_modifier_fires_only_while_it_is_held() {
    designate(&["D"]);
    assert!(!input::matches_chord("D+W", Key::W, Modifiers::NONE));
    note_events(&[key(Key::D, true)]);
    assert_eq!(held(), vec![Key::D]);
    assert!(input::matches_chord("D+W", Key::W, Modifiers::NONE));
    assert!(input::matches_chord("D+Shift+W", Key::W, Modifiers::SHIFT));
    // Exact, like the other modifiers: plain W waits for D's release.
    assert!(!input::matches_chord("W", Key::W, Modifiers::NONE));
    note_events(&[key(Key::D, false)]);
    assert!(held().is_empty());
    assert!(input::matches_chord("W", Key::W, Modifiers::NONE));
    assert!(!input::matches_chord("D+W", Key::W, Modifiers::NONE));
    designate(&[]);
}

#[test]
fn a_modifier_on_its_own_runs_nothing() {
    designate(&["D"]);
    assert!(!input::matches_chord("D", Key::D, Modifiers::NONE));
    assert!(!input::matches_chord("Shift+D", Key::D, Modifiers::SHIFT));
    designate(&[]);
    assert!(input::matches_chord("D", Key::D, Modifiers::NONE));
}

#[test]
fn two_modifiers_must_both_be_held_and_focus_loss_lets_go() {
    designate(&["D", "Space"]);
    note_events(&[key(Key::Space, true), key(Key::D, true)]);
    assert!(input::matches_chord("Space+D+F", Key::F, Modifiers::NONE));
    assert!(input::matches_chord("D+Space+F", Key::F, Modifiers::NONE));
    assert!(!input::matches_chord("D+F", Key::F, Modifiers::NONE));
    note_events(&[Event::WindowFocused(false)]);
    assert!(held().is_empty());
    designate(&[]);
}

#[test]
fn chords_with_modifier_keys_parse_and_compare() {
    assert!(input::chord("D+Shift+W").is_some());
    assert!(input::same_chord("D+W", "D+W"));
    assert!(!input::same_chord("D+W", "W"));
    assert!(!input::same_chord("D+W", "E+W"));
    assert_eq!(custom_modifiers::parts("Space+Shift+E"), vec!["Space"]);
    assert!(custom_modifiers::parts("Shift++").is_empty());
}

#[test]
fn modifier_keys_save_and_load_with_the_map() {
    let mut keys = Keys::factory();
    keys.modifiers = vec!["D".into()];
    keys.actions.insert("Move".into(), "D+W".into());
    let file = keymap_file::diff_from(&Keys::factory(), &keys);
    assert_eq!(file.modifiers, Some(vec!["D".to_owned()]));
    let bytes = serde_json::to_vec(&file).unwrap();
    let back = keymap_file::apply(&keymap_file::read(&bytes).unwrap());
    assert_eq!(back, keys);
    // A map without modifier keys writes nothing about them.
    let plain = keymap_file::diff_from(&Keys::factory(), &Keys::factory());
    assert!(
        !String::from_utf8(serde_json::to_vec(&plain).unwrap())
            .unwrap()
            .contains("modifiers")
    );
}

#[test]
fn the_recorder_writes_held_modifiers_first_and_skips_the_modifier() {
    use crate::settings::input_map_editor::{Captured, capture};
    designate(&["D"]);
    note_events(&[key(Key::D, true)]);
    assert_eq!(capture(&[key(Key::D, true)], &[]), None);
    assert_eq!(
        capture(&[key(Key::W, true)], &[]),
        Some(Captured::Chord("D+W".into()))
    );
    designate(&[]);
}
