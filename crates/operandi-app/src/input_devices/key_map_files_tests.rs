//! Key map files and the Key Maps folder (G9, IM-40/IM-42).
use crate::input_devices::input;
use crate::input_devices::key_map_files::{self, FOLDER};
use crate::input_devices::keymap_file::{self, Keys};

/// A fresh scratch folder in the temp folder.
fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "operandi-key-map-files-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The factory keys with `action` on `chord`.
fn with(action: &str, chord: &str) -> Keys {
    let mut keys = Keys::factory();
    keys.actions.insert(action.into(), chord.into());
    keys
}

#[test]
fn an_export_reads_back_and_says_only_what_changed() {
    let dir = scratch("export");
    let path = dir.join("Mine.json");
    let keys = with("Move", "Ctrl+Alt+Shift+M");
    std::fs::write(&path, key_map_files::export_bytes(&keys).unwrap()).unwrap();
    let file = key_map_files::read_file(&path).unwrap();
    assert_eq!(keymap_file::apply(&file), keys);
    // A moved key is one change, not two.
    assert_eq!(key_map_files::change_count(&file), 1);
}

#[test]
fn an_import_wins_over_a_clashing_key_and_keeps_the_rest() {
    // Mine: Freeze on Ctrl+Alt+Shift+F. The file: Move on that chord.
    let mine = with("Freeze", "Ctrl+Alt+Shift+F");
    let theirs = keymap_file::diff(&with("Move", "Ctrl+Alt+Shift+F"));
    let merged = key_map_files::import(mine.clone(), &theirs);
    assert_eq!(merged.actions["Move"], "Ctrl+Alt+Shift+F");
    assert_eq!(merged.actions["Freeze"], "", "the clashing key let go");
    // Everything else is as it was.
    for (action, chord) in &mine.actions {
        if action != "Move" && action != "Freeze" {
            assert_eq!(&merged.actions[action], chord, "{action}");
        }
    }
}

#[test]
fn files_that_are_not_key_maps_are_refused() {
    let dir = scratch("refused");
    let junk = dir.join("junk.json");
    std::fs::write(&junk, b"{not json").unwrap();
    assert!(key_map_files::read_file(&junk).is_err());
    // A version 1 whole map isn't a key map file.
    std::fs::write(
        &junk,
        serde_json::to_vec(&input::default_bindings()).unwrap(),
    )
    .unwrap();
    assert!(key_map_files::read_file(&junk).is_err());
    // A key Operandi can't read.
    let mut bad = keymap_file::diff(&Keys::factory());
    bad.bindings
        .push(crate::input_devices::keymap::Binding::row(
            "Move",
            "Ctrl+Nope",
        ));
    std::fs::write(&junk, serde_json::to_vec(&bad).unwrap()).unwrap();
    let error = key_map_files::read_file(&junk).unwrap_err();
    assert!(error.contains("doesn't understand"), "{error}");
    assert!(key_map_files::read_file(&dir.join("missing.json")).is_err());
}

#[test]
fn the_key_maps_folder_loads_in_name_order_under_the_users_own_keys() {
    let dir = scratch("folder");
    let folder = dir.join(FOLDER);
    std::fs::create_dir_all(&folder).unwrap();
    let write = |name: &str, keys: &Keys| {
        std::fs::write(
            folder.join(name),
            key_map_files::export_bytes(keys).unwrap(),
        )
        .unwrap();
    };
    // b.json loads after A.json (case ignored), so its Move wins.
    write("b.json", &with("Move", "Ctrl+Alt+Shift+2"));
    write("A.json", &with("Move", "Ctrl+Alt+Shift+1"));
    std::fs::write(folder.join("notes.txt"), b"not a key map").unwrap();
    std::fs::write(folder.join("broken.json"), b"{").unwrap();
    let input_map = dir.join("input-map.json");
    let base = key_map_files::base_beside(&input_map);
    assert_eq!(base.actions["Move"], "Ctrl+Alt+Shift+2");
    // No input-map.json yet: the folder's keys are the keys.
    assert_eq!(input::load_keys(&input_map), base);
    // The user's own file is measured against the folder: saving the base
    // writes nothing, and a change of theirs loads back over it.
    let mine = {
        let mut k = base.clone();
        k.actions.insert("Rotate".into(), "Ctrl+Alt+Shift+R".into());
        k
    };
    let bytes = input::keymap_json(&input_map, &mine).unwrap();
    let file = keymap_file::read(&bytes).unwrap();
    assert_eq!(file.bindings.len(), 1, "{:?}", file.bindings);
    std::fs::write(&input_map, bytes).unwrap();
    assert_eq!(input::load_keys(&input_map), mine);
    // Taking the files away takes their keys away.
    std::fs::remove_dir_all(&folder).unwrap();
    let loaded = input::load_keys(&input_map);
    assert_eq!(loaded.actions["Move"], Keys::factory().actions["Move"]);
    assert_eq!(loaded.actions["Rotate"], "Ctrl+Alt+Shift+R");
}
