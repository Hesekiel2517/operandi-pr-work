//! input-map.json saved as a diff from the factory keys (G4, IM-40/41).
use crate::input_devices::input;
use crate::input_devices::keymap_file::{self, KeymapFile, VERSION};

fn factory() -> keymap_file::Actions {
    input::default_bindings()
}

/// A scratch file in the temp folder.
fn temp_file(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "operandi-keymap-file-{}-{name}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("input-map.json")
}

#[test]
fn the_factory_map_saves_as_an_empty_diff() {
    let file = keymap_file::diff(&factory());
    assert_eq!(file.version, VERSION);
    assert!(file.bindings.is_empty() && file.removed.is_empty());
}

#[test]
fn only_changes_are_saved_and_they_load_back() {
    let mut mine = factory();
    mine.insert("Move".into(), "Ctrl+Alt+Shift+M".into());
    mine.insert("Rotate".into(), String::new());
    mine.insert("Freeze".into(), "Ctrl+Shift+F".into());
    mine.insert("Items List: Add Locator".into(), "Ctrl+Alt+Shift+K".into());
    let file = keymap_file::diff(&mine);
    // Move moved (removed + added), Rotate cleared, Freeze gained a key,
    // the Items list's L moved.
    assert_eq!(file.bindings.len(), 3, "{:?}", file.bindings);
    assert_eq!(file.removed.len(), 3, "{:?}", file.removed);
    let path = temp_file("round-trip");
    std::fs::write(&path, keymap_file::to_json(&mine).unwrap()).unwrap();
    assert_eq!(input::load_bindings(&path), mine);
    // The file says only that much.
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("\"Scale\""), "{text}");
}

#[test]
fn a_new_factory_key_arrives_unless_the_users_key_has_its_chord() {
    // A file saved before "Select Item Channels" had Z: nothing about it,
    // so the factory Z simply arrives.
    let empty = KeymapFile {
        version: VERSION,
        ..Default::default()
    };
    assert_eq!(keymap_file::apply(&empty)["Select Item Channels"], "Z");
    // The user's own Z on another Items-mode key would clash with it:
    // the user's key keeps Z and the factory key starts unassigned.
    let mut mine = factory();
    mine.remove("Select Item Channels");
    mine.insert("Parent".into(), "Z".into());
    let loaded = keymap_file::apply(&keymap_file::diff(&mine));
    assert_eq!(loaded["Parent"], "Z");
    assert_eq!(loaded["Select Item Channels"], "");
    assert!(input::bindings_valid(&loaded));
    // A Z that works everywhere is less specific: both stay, and Items
    // mode's Z wins in Items mode (IM-22).
    let mut mine = factory();
    mine.insert("Freeze".into(), "Z".into());
    let loaded = keymap_file::apply(&keymap_file::diff(&mine));
    assert_eq!(loaded["Freeze"], "Z");
    assert_eq!(loaded["Select Item Channels"], "Z");
}

#[test]
fn version_1_maps_still_load_and_damaged_files_are_the_factory_map() {
    let path = temp_file("v1");
    let mut old = factory();
    old.insert("Move".into(), "Shift+W".into());
    std::fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
    assert_eq!(input::load_bindings(&path)["Move"], "Shift+W");
    std::fs::write(&path, b"{ not json").unwrap();
    assert_eq!(input::load_bindings(&path), factory());
}
