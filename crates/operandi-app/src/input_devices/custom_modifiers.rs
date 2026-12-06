//! Custom modifier keys (input-map spec G13, IM-06): any ordinary key the
//! user designates works like Shift or Alt. While it is held, other keys
//! run the chords that name it ("D+W", "Space+Shift+E"), and on its own it
//! runs nothing.
//!
//! A chord names a custom modifier as a part before the last that is a key's name
//! (`input::chord` accepts such parts). Which keys are modifiers is part of
//! the user's keys (`keymap_file::Keys::modifiers`); which of them are held
//! is followed from the window's key events each frame. Both are kept per
//! thread, like the rest of the frame's input state: the app runs on one
//! thread, and each test on its own.
//!
//! Provisional (SPECIFICATION_QUESTIONS IM-Q4): the designated key's own
//! keys stop working while it is a modifier, and keys that name a modifier
//! the user later removes stay in the map but never fire.
use eframe::egui::{Event, Key};
use std::cell::RefCell;

/// Keys that can't become modifiers: Escape cancels recording and closes
/// things, and the real modifiers already are.
const REFUSED: [Key; 1] = [Key::Escape];

#[derive(Default)]
struct State {
    designated: Vec<Key>,
    held: Vec<Key>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// Whether `part` of a chord names a key (a custom modifier when it isn't
/// the chord's last part).
pub fn is_key_name(part: &str) -> bool {
    Key::from_name(part).is_some()
}

/// Why `key` can't be a modifier, or `None` when it can.
pub fn refusal(key: Key) -> Option<&'static str> {
    REFUSED
        .contains(&key)
        .then_some("Escape can't be a modifier key")
}

/// The parts of `chord` that name custom modifiers: every part but the
/// last that is a key's name.
pub fn parts(chord: &str) -> Vec<&str> {
    let mut parts: Vec<&str> = chord.split('+').collect();
    parts.pop();
    parts.retain(|p| is_key_name(p));
    parts
}

/// The custom modifiers `chord` names, as keys, sorted.
pub fn named(chord: &str) -> Vec<Key> {
    let mut keys: Vec<Key> = parts(chord)
        .into_iter()
        .filter_map(Key::from_name)
        .collect();
    keys.sort();
    keys.dedup();
    keys
}

/// Make `names` the designated modifier keys. A key no longer designated
/// stops counting as held.
pub fn set_designated(names: &[String]) {
    let keys: Vec<Key> = names.iter().filter_map(|n| Key::from_name(n)).collect();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.designated != keys {
            s.held.retain(|k| keys.contains(k));
            s.designated = keys;
        }
    });
}

/// Whether `key` is a designated modifier.
pub fn is_designated(key: Key) -> bool {
    STATE.with(|s| s.borrow().designated.contains(&key))
}

/// The designated modifiers held now, sorted.
pub fn held() -> Vec<Key> {
    STATE.with(|s| s.borrow().held.clone())
}

/// Follow the frame's key events: a designated key's press holds it, its
/// release lets go. Losing the window's focus lets go of all of them (the
/// release may happen elsewhere).
pub fn note_events(events: &[Event]) {
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        if s.designated.is_empty() {
            s.held.clear();
            return;
        }
        for event in events {
            match event {
                Event::Key {
                    key,
                    pressed,
                    modifiers,
                    ..
                } => {
                    let key = if modifiers.shift {
                        crate::input_devices::input::unshifted(*key)
                    } else {
                        *key
                    };
                    if !s.designated.contains(&key) {
                        continue;
                    }
                    if *pressed {
                        if !s.held.contains(&key) {
                            s.held.push(key);
                            s.held.sort();
                        }
                    } else {
                        s.held.retain(|k| *k != key);
                    }
                }
                Event::WindowFocused(false) => s.held.clear(),
                _ => {}
            }
        }
    });
}

/// Whether the custom modifiers `chord` names are exactly the ones held,
/// and `key` isn't a modifier itself (a modifier on its own runs nothing).
pub fn agree(chord: &str, key: Key) -> bool {
    STATE.with(|s| {
        let s = s.borrow();
        if s.designated.is_empty() {
            return parts(chord).is_empty();
        }
        !s.designated.contains(&key) && named(chord) == s.held
    })
}

/// The held custom modifiers as a chord's leading text ("D+"), for the
/// Input Map's recorder.
pub fn held_prefix() -> String {
    held().iter().map(|k| format!("{}+", k.name())).collect()
}

/// How many of `chords` use the custom modifier `name`.
pub fn uses<'a>(chords: impl IntoIterator<Item = &'a str>, name: &str) -> usize {
    chords
        .into_iter()
        .filter(|chord| parts(chord).iter().any(|p| p.eq_ignore_ascii_case(name)))
        .count()
}
