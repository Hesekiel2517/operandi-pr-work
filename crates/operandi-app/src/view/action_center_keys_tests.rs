//! #144 (Leo, 2026-11-29): Option+A, Option+W and Option+S (Alt on other
//! systems) choose the Automatic, Origin and Selection Action Centers.
use crate::tests::{box_app, draw};
use crate::*;

const SIZE: Vec2 = vec2(1200., 800.);

fn alt(key: Key, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::ALT,
    }
}

#[test]
fn alt_a_w_s_choose_automatic_origin_and_selection() {
    let mut a = box_app();
    let ctx = Context::default();
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(pos2(600., 400.))],
    );
    for (key, center, axis) in [
        (Key::A, CenterMode::Automatic, AxisOrientation::World),
        // AC-RULES v6 step 5: the Origin mode is Origin center + Origin axis
        // (A-ORIGIN, World always).
        (Key::W, CenterMode::Origin, AxisOrientation::Origin),
        (Key::S, CenterMode::Selection, AxisOrientation::Selection),
        (Key::A, CenterMode::Automatic, AxisOrientation::World),
    ] {
        draw(&mut a, &ctx, SIZE, vec![alt(key, true)]);
        draw(&mut a, &ctx, SIZE, vec![alt(key, false)]);
        assert_eq!(
            a.editor.action_context,
            ActionContext { center, axis },
            "Alt+{key:?}: {}",
            a.status
        );
    }
}

/// The factory map has the three chords, each on its own, and a saved map
/// that already gave one of them to another action keeps it.
#[test]
fn the_keys_are_free_in_the_factory_map_and_yield_to_a_saved_one() {
    let map = input::default_bindings();
    for (action, chord) in [
        ("Action Center Automatic", "Alt+A"),
        ("Action Center Origin", "Alt+W"),
        ("Action Center Selection", "Alt+S"),
    ] {
        assert_eq!(map[action], chord);
        let (mods, key) = input::chord(chord).unwrap();
        let users: Vec<_> = map
            .iter()
            .filter(|(_, b)| input::matches_chord(b, key, mods))
            .map(|(a, _)| a.as_str())
            .collect();
        assert_eq!(users, [action], "{chord}");
    }
    let dir = std::env::temp_dir().join(format!("operandi-ac-keys-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("input.json");
    std::fs::write(&path, r#"{"Loop": "Alt+S"}"#).unwrap();
    let loaded = input::load_bindings(&path);
    assert_eq!(loaded["Loop"], "Alt+S");
    assert_eq!(loaded["Action Center Selection"], "");
    assert_eq!(loaded["Action Center Automatic"], "Alt+A");
    let _ = std::fs::remove_dir_all(&dir);
}
