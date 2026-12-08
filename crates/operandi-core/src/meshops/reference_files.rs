//! Reference items' files (reference_item.rs): read once and kept, and
//! shown under their items in the evaluated scene (`evaluate.rs`). Filed
//! with the evaluation step that uses them.
use crate::{Item, Scene};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

// ------------------------------------------------------------ member ids

/// Evaluated members get ids from here up (below the Replicators' copies,
/// `replicator::copy_id`), out of the document's reach.
const MEMBER_BASE: u64 = 1 << 61;
/// Members per Reference item in the id space.
const MEMBER_BITS: u32 = 24;

/// The evaluated scene's id of item number `k` of `reference`'s file.
pub fn member_id(reference: u64, k: usize) -> u64 {
    MEMBER_BASE | (reference << MEMBER_BITS) | (k as u64 & ((1 << MEMBER_BITS) - 1))
}

/// The Reference item an evaluated member belongs to; `None` for a
/// document item (or a Replicator copy).
pub fn member_reference(id: u64) -> Option<u64> {
    (MEMBER_BASE..1 << 62)
        .contains(&id)
        .then_some((id & !MEMBER_BASE) >> MEMBER_BITS)
}

// ------------------------------------------------------------ file cache

struct Entry {
    /// The file's modification time when it was read.
    stamp: Option<SystemTime>,
    content: std::result::Result<Arc<Scene>, String>,
}

fn cache() -> &'static Mutex<HashMap<PathBuf, Entry>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, Entry>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Read `path` as a scene: an Operandi scene, or any file Import reads
/// (USD through the importer the app registers).
fn read(path: &Path) -> std::result::Result<Scene, String> {
    if !path.is_file() {
        return Err(format!("{} is missing", path.display()));
    }
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if ext == "opscene" {
        return crate::persistence::load(path).map_err(|e| e.to_string());
    }
    if crate::interchange::is_importable(path) {
        return crate::interchange::import(path)
            .map(|i| i.scene)
            .map_err(|e| e.to_string());
    }
    Err(format!(
        "{} isn't a file a Reference can link",
        path.display()
    ))
}

/// `file`'s contents, read the first time they're asked for and kept
/// until [`reload`]. An error (missing or unreadable file) is kept too,
/// so a missing file isn't looked for every frame.
pub fn content(file: &str) -> std::result::Result<Arc<Scene>, String> {
    let path = PathBuf::from(file);
    let mut cache = cache().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(entry) = cache.get(&path) {
        return entry.content.clone();
    }
    let stamp = modified(&path);
    let content = read(&path).map(Arc::new);
    cache.insert(
        path,
        Entry {
            stamp,
            content: content.clone(),
        },
    );
    content
}

/// Forget `file`'s contents, so the next [`content`] reads it again.
pub fn reload(file: &str) {
    cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(Path::new(file));
}

/// Whether `file` changed on disk (or appeared, or went) since it was
/// read. False for a file not read yet.
pub fn changed_on_disk(file: &str) -> bool {
    let path = Path::new(file);
    let cache = cache().lock().unwrap_or_else(|e| e.into_inner());
    cache.get(path).is_some_and(|e| {
        let now = modified(path);
        now != e.stamp || (now.is_some() && e.content.is_err())
    })
}

/// The items of `content` a Reference shows: everything but environments
/// (a scene has its own) and texture items (shading, not shown).
fn shown(item: &Item) -> bool {
    item.environment.is_none() && !item.is_texture_item()
}

/// `scene` with each shown Reference item's file contents added under it
/// (ids from [`member_id`]); `None` when it has no Reference item.
/// References inside a referenced Operandi scene are followed a few
/// levels deep.
pub fn expand(scene: &Scene) -> Option<Scene> {
    expand_within(scene, 4)
}

fn expand_within(scene: &Scene, depth: u32) -> Option<Scene> {
    if depth == 0 || !scene.items.iter().any(|i| i.reference.is_some()) {
        return None;
    }
    let mut out = scene.clone();
    for item in scene.items.iter().filter(|i| i.reference.is_some()) {
        if !scene.shows(item) {
            continue;
        }
        let Some(Ok(content)) = item.reference.as_ref().map(|r| content(&r.file)) else {
            continue;
        };
        let nested = expand_within(&content, depth - 1);
        let content = nested.as_ref().unwrap_or(&content);
        let kept: Vec<&Item> = content.items.iter().filter(|i| shown(i)).collect();
        let ids: HashMap<u64, u64> = kept
            .iter()
            .enumerate()
            .map(|(k, i)| (i.id, member_id(item.id, k)))
            .collect();
        for member in kept {
            let mut m = member.clone();
            m.id = ids[&member.id];
            m.parent = Some(
                member
                    .parent
                    .and_then(|p| ids.get(&p).copied())
                    .unwrap_or(item.id),
            );
            m.instance_of = member.instance_of.and_then(|p| ids.get(&p).copied());
            m.reference = None;
            out.items.push(m);
        }
    }
    Some(out)
}
