//! Key map files (input-map spec 2026-12-04, gap G9; IM-40, IM-42).
//!
//! - **Export Key Map** writes the keys the user changed (a version 2
//!   `keymap_file` diff, measured against the factory keys so it works on
//!   any machine) to a file of their choosing, to share or keep.
//! - **Import Key Map** reads such a file and lays its changes over the
//!   keys being edited: the file's keys win, and a key of yours that would
//!   clash with one of them (same chord, overlapping scope, equally
//!   specific) lets it go, as a new factory key does (keymap_file.rs).
//! - **The Key Maps folder** (beside input-map.json): every `.json` key map
//!   in it loads at each start, in name order, on top of the factory keys
//!   (IM-40's "merged in at start"), and the user's own input-map.json
//!   is a diff on top of that. Taking a file out of the folder takes its
//!   keys away at the next start.
//!
//! Only Operandi's own key map files are read here; the reference app's
//! are `reference_keymap.rs`'s.
use crate::input_devices::input;
use crate::input_devices::keymap_file::{self, KeymapFile, Keys};
use std::path::{Path, PathBuf};

/// The folder of key maps that load at every start, beside input-map.json.
pub const FOLDER: &str = "Key Maps";

/// The file type key maps are saved as.
pub const EXTENSION: &str = "json";

/// The largest key map file read: a full map with every key moved is
/// well under 200 KB, so anything far bigger isn't one.
const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// The Key Maps folder that belongs with the input map file at
/// `input_map`.
pub fn folder_beside(input_map: &Path) -> PathBuf {
    input_map
        .parent()
        .map_or_else(|| PathBuf::from(FOLDER), |dir| dir.join(FOLDER))
}

/// The key map files in `folder`, in the order they load (by name, case
/// ignored).
pub fn folder_files(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return vec![];
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
        })
        .collect();
    files.sort_by_key(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    });
    files
}

/// Whether every key in `keys` is one Operandi reads.
fn keys_valid(keys: &Keys) -> bool {
    input::chords_valid(&keys.actions)
        && keys.extras.iter().all(|b| input::chord(&b.chord).is_some())
}

/// The bytes of the key map file at `path`, or why they can't be read.
pub fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if size > MAX_BYTES {
        return Err("it is too big to be a key map".into());
    }
    std::fs::read(path).map_err(|e| e.to_string())
}

/// The key map file at `path`, or why it can't be used.
pub fn read_file(path: &Path) -> Result<KeymapFile, String> {
    let bytes = read_bytes(path)?;
    let file = keymap_file::read(&bytes).ok_or("it isn't an Operandi key map")?;
    if !keys_valid(&keymap_file::apply(&file)) {
        return Err("it has keys Operandi doesn't understand".into());
    }
    Ok(file)
}

/// The factory keys with every usable key map in `folder` laid over them,
/// in name order. A file that can't be read is left out.
pub fn base_keys(folder: &Path) -> Keys {
    folder_files(folder)
        .iter()
        .filter_map(|path| read_file(path).ok())
        .fold(Keys::factory(), |keys, file| {
            keymap_file::apply_onto(keys, &file)
        })
}

/// The base keys for the input map file at `input_map`: the factory keys
/// plus its Key Maps folder.
pub fn base_beside(input_map: &Path) -> Keys {
    base_keys(&folder_beside(input_map))
}

/// `keys` with the key map `file` laid over them (Import Key Map).
pub fn import(keys: Keys, file: &KeymapFile) -> Keys {
    keymap_file::apply_onto(keys, file)
}

/// How many keys a file changes: added, moved or taken away.
pub fn change_count(file: &KeymapFile) -> usize {
    let moved = file
        .bindings
        .iter()
        .filter(|b| file.removed.iter().any(|r| r.command == b.command))
        .count();
    file.bindings.len() + file.removed.len() - moved + file.extras.len() + file.extras_removed.len()
}

/// `keys` as an exported key map's bytes: what they change from the
/// factory keys, so the file means the same on any machine.
pub fn export_bytes(keys: &Keys) -> Result<Vec<u8>, String> {
    if !keys_valid(keys) {
        return Err("some keys can't be used".into());
    }
    keymap_file::to_json(keys)
}
