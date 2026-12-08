//! Zero-byte files: what an online-only Dropbox file is on disk until it's
//! downloaded (Leo, 2026-11-29). Opening or importing one must give an
//! error or an empty result, never a panic.
use operandi_core::interchange;
use std::path::PathBuf;

fn empty_file(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-empty-files-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, b"").unwrap();
    path
}

#[test]
fn an_empty_scene_file_is_an_error() {
    let path = empty_file("empty.opscene");
    assert!(operandi_core::persistence::load(&path).is_err());
}

#[test]
fn an_empty_lxo_file_is_an_error() {
    let path = empty_file("empty.lxo");
    let mut keep_going = |_: &str| true;
    let mut control = operandi_core::lxo::Control::new(&mut keep_going);
    assert!(operandi_core::lxo::load(&path, &mut control).is_err());
}

#[test]
fn importing_an_empty_file_never_panics() {
    let mut panicked = Vec::new();
    for extension in interchange::IMPORT_EXTENSIONS {
        let path = empty_file(&format!("empty.{extension}"));
        let result = std::panic::catch_unwind(|| {
            let _ = interchange::import_with(&path, &Default::default());
        });
        if result.is_err() {
            panicked.push(extension);
        }
    }
    assert!(panicked.is_empty(), "panicked on empty {panicked:?}");
}
