//! Stored macros (UIC-235, MAC-21): each is a file in the user's Macros
//! folder, `<name>.lxm`, in the format of `macro_file`. A stored macro
//! runs by its name (`@{My Macro}`), any other macro file by its path.
use operandi_core::macro_file::{self, EXTENSION, MacroFile};
use std::path::{Path, PathBuf};

/// One stored macro as the Scripts tab lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Stored {
    pub(crate) name: String,
    pub(crate) file: MacroFile,
}

/// The macros in `folder` by name. A file that isn't a macro is left out;
/// a missing folder has none.
pub(crate) fn list(folder: &Path) -> Vec<Stored> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut stored: Vec<Stored> = files
        .filter_map(|file| {
            let path = file.path();
            let name = name_of(&path)?;
            let file = read(&path).ok()?;
            Some(Stored { name, file })
        })
        .collect();
    stored.sort_by_key(|s| (s.name.to_lowercase(), s.name.clone()));
    stored
}

/// The name a file in the Macros folder is stored under.
fn name_of(path: &Path) -> Option<String> {
    let ours = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION));
    let name = path.file_stem()?.to_str()?;
    (ours && macro_file::check_name(name).is_ok()).then(|| name.to_owned())
}

/// The file of the stored macro `name`. Letter case doesn't count, as it
/// doesn't for file names on macOS and Windows.
pub(crate) fn find(folder: &Path, name: &str) -> Option<PathBuf> {
    let files = std::fs::read_dir(folder).ok()?.flatten();
    // The names come from the folder's own list: asking for the file as
    // typed gives the typed letter case back on macOS and Windows.
    let named = files.filter_map(|file| Some((name_of(&file.path())?, file.path())));
    let same = named.filter(|(n, _)| n.to_lowercase() == name.to_lowercase());
    // The exact name goes before one that differs in letter case.
    same.min_by_key(|(n, _)| (n != name, n.clone()))
        .map(|(_, path)| path)
}

/// Where the macro `name` is stored.
pub(crate) fn path_for(folder: &Path, name: &str) -> PathBuf {
    folder.join(format!("{name}.{EXTENSION}"))
}

/// Whether `given` after `@` is a file's path rather than a stored name,
/// which can't hold these letters (`check_name`).
pub(crate) fn is_path(given: &str) -> bool {
    given.contains(['/', '\\', ':'])
}

pub(crate) fn read(path: &Path) -> Result<MacroFile, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("Couldn't read {}: {e}", path.display()))?;
    macro_file::parse(&text)
}

/// Writes a macro's text, making the folder when it is missing.
pub(crate) fn write(path: &Path, text: &str) -> Result<(), String> {
    let failed = |e: String| format!("Couldn't save {}: {e}", path.display());
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| failed(e.to_string()))?;
    }
    operandi_files::write_atomic(path, text.as_bytes()).map_err(|e| failed(e.to_string()))
}
