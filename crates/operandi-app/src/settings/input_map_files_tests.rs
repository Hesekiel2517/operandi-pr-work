//! Export Key Map / Import Key Map in the Input Map and from scripts (G9,
//! IM-38, IM-42, KF-43).
use crate::input_devices::key_map_files;
use crate::*;

/// A key map file holding `action` on `chord`, in a scratch folder.
fn key_map(name: &str, action: &str, chord: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "operandi-input-map-files-{}-{name}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let mut keys = crate::input_devices::keymap_file::Keys::factory();
    keys.actions.insert(action.into(), chord.into());
    let path = dir.join(format!("{name}.json"));
    std::fs::write(&path, key_map_files::export_bytes(&keys).unwrap()).unwrap();
    path
}

#[test]
fn an_import_in_the_input_map_waits_for_save_and_cancel_drops_it() {
    let mut a = Operandi::empty();
    let path = key_map("open", "Move", "Ctrl+Alt+Shift+M");
    a.open_input_map();
    a.key_map_file_chosen(false, &path);
    assert!(a.status.contains("Imported 1 key change"), "{}", a.status);
    assert_eq!(a.input_map_ui.bindings_draft["Move"], "Ctrl+Alt+Shift+M");
    assert_ne!(
        a.global_keys.actions["Move"], "Ctrl+Alt+Shift+M",
        "not saved"
    );
    // Cancel: the saved keys are untouched, and reopening shows them.
    a.show_bindings = false;
    a.open_input_map();
    assert_ne!(a.input_map_ui.bindings_draft["Move"], "Ctrl+Alt+Shift+M");
    // Import then Save keeps it.
    a.key_map_file_chosen(false, &path);
    a.save_input_map();
    assert_eq!(a.global_keys.actions["Move"], "Ctrl+Alt+Shift+M");
    let saved = input::load_keys(&a.environment.paths().input_map());
    assert_eq!(saved.actions["Move"], "Ctrl+Alt+Shift+M");
}

#[test]
fn scripts_export_and_import_and_bad_files_say_why() {
    let mut a = Operandi::empty();
    a.execute("operandi.key.bind key:Ctrl+Alt+Shift+K command:{Add Locator} panel:itemsList");
    let dir = std::env::temp_dir().join(format!(
        "operandi-input-map-files-{}-script",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("Shared Keys.json");
    a.execute(&format!("operandi.key.exportMap {{{}}}", out.display()));
    assert!(a.status.contains("exported"), "{}", a.status);
    // A fresh app imports it, saved at once with the Input Map closed.
    let mut b = Operandi::empty();
    b.execute(&format!("operandi.key.importMap {{{}}}", out.display()));
    assert!(a.status.contains("exported"), "{}", a.status);
    assert!(
        b.global_keys
            .extras
            .iter()
            .any(|k| k.chord == "Ctrl+Alt+Shift+K" && k.command == "Add Locator"),
        "{}",
        b.status
    );
    let junk = dir.join("junk.json");
    std::fs::write(&junk, b"{").unwrap();
    b.execute(&format!("operandi.key.importMap {{{}}}", junk.display()));
    assert!(
        b.status.contains("isn't an Operandi key map"),
        "{}",
        b.status
    );
}

#[test]
fn a_reference_key_map_opens_the_input_map_with_a_report_and_saves_nothing() {
    let mut a = Operandi::empty();
    let dir = std::env::temp_dir().join(format!(
        "operandi-input-map-files-{}-reference",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("user.cfg");
    std::fs::write(
        &path,
        "<?xml version=\"1.0\"?><configuration><atom type=\"InputRemapping\">\
         <hash type=\"Region\" key=\".global+(stateless)+.anywhere@ctrl-alt-shift-j\">Undo</hash>\
         <hash type=\"Event\" key=\"view3DNavigate+(stateless)+rotate\">alt-lmb</hash>\
         </atom></configuration>",
    )
    .unwrap();
    let before = a.global_keys.clone();
    a.execute(&format!("operandi.key.importMap {{{}}}", path.display()));
    assert!(a.show_bindings, "the Input Map opens: {}", a.status);
    assert!(a.status.contains("1 bound"), "{}", a.status);
    let report = a.input_map_ui.import_report.clone().unwrap();
    assert!(report.contains("Mouse"), "{report}");
    assert!(
        a.input_map_ui
            .extra_keys_draft
            .iter()
            .any(|b| b.command == "Undo" && input::same_chord(&b.chord, "Alt+Shift+Cmd+J"))
    );
    assert_eq!(a.global_keys, before, "nothing saved until Save Input Map");
    a.save_input_map();
    assert!(
        a.global_keys
            .extras
            .iter()
            .any(|b| b.command == "Undo" && input::same_chord(&b.chord, "Alt+Shift+Cmd+J"))
    );
}
