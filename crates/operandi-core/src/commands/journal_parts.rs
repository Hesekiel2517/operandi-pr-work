//! A recovery journal that rewrites only what changed.
//!
//! The journal of a scene was the whole scene in one file, written again
//! after every change: 9 GB for a tester's 47-million-triangle scene, to
//! record that one point of one small part had moved (2026-12-06).
//!
//! Here a journal is a small scene file plus a folder beside it. Every
//! mesh of [`PART_POLYGONS`] polygons or more is kept in a file of its own
//! in that folder, named after the mesh's content stamp
//! (`MeshSlot::stamp`: equal stamps mean equal contents), and the small
//! file lists them ([`JournalPart`]). A write then goes:
//!
//! 1. write the mesh files that aren't there yet, each atomically;
//! 2. write the small file atomically (the swap that makes the new
//!    journal the journal);
//! 3. remove the mesh files the small file no longer names.
//!
//! A crash at any point leaves the previous small file with every mesh
//! file it names, so the journal on disk is always a whole scene. Stamps
//! count from 1 in every run of the program, so the file names carry a
//! token of the run that wrote them: a later run never mistakes an older
//! run's file for one of its own meshes.
//!
//! A journal written whole (older builds, and scenes with no big mesh)
//! reads the same way: it simply names no parts.
use super::persistence::{self, JournalPart};
use crate::{MeshSlot, Result, Scene};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Meshes of at least this many polygons get a file of their own; smaller
/// ones stay in the small file. The figure is the one from which a mesh's
/// lists are written packed (mesh_pack.rs): below it a mesh is a few
/// kilobytes and a file each would cost more than it saves.
pub const PART_POLYGONS: usize = 1024;

/// The extension of a mesh file in a journal's parts folder.
const PART_EXTENSION: &str = "opmesh";

/// What one [`save`] did, for the caller's log and tests.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Written {
    /// Mesh files written by this save.
    pub written: usize,
    /// Mesh files already there from an earlier save.
    pub kept: usize,
}

/// The folder that holds the mesh files of the journal at `path`.
pub fn parts_folder(path: &Path) -> PathBuf {
    path.with_extension("parts")
}

/// This run's token in mesh file names: its process id and start time.
fn run_token() -> &'static str {
    static TOKEN: OnceLock<String> = OnceLock::new();
    TOKEN.get_or_init(|| {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        format!("{:x}-{now:x}", std::process::id())
    })
}

/// The file name of the mesh with `stamp`, written by this run.
fn part_name(stamp: u64) -> String {
    format!("{}-{stamp}.{PART_EXTENSION}", run_token())
}

/// How many mesh files are written at once. Encoding and syncing 1,301
/// files one after another took 36 s on a 47-million-triangle scene; a
/// few at a time shares the work between cores, and no more than a few,
/// because a packed mesh is opened into a temporary copy while it is
/// written and the journal must not cost the memory it is there to save.
const PART_WRITERS: usize = 4;

/// Writes the journal of `scene` at `path`; `None`, with the previous
/// journal untouched, when `go_on` (asked before every piece of every
/// file) called it off.
pub fn save(
    path: &Path,
    scene: &Scene,
    go_on: impl Fn() -> bool + Sync,
) -> Result<Option<Written>> {
    persistence::guard_destination(path, scene)?;
    persistence::check_for_save(scene)?;
    let folder = parts_folder(path);
    let mut skeleton = scene.clone();
    let mut parts = Vec::new();
    let mut names = BTreeSet::new();
    let mut missing = Vec::new();
    for (at, item) in skeleton.items.iter_mut().enumerate() {
        if item.mesh.polygon_count() < PART_POLYGONS {
            continue;
        }
        let name = part_name(item.mesh.stamp());
        // Two items sharing a mesh share its file.
        if names.insert(name.clone()) && !folder.join(&name).exists() {
            missing.push((folder.join(&name), at));
        }
        parts.push(JournalPart {
            item: item.id,
            file: name,
        });
        item.mesh = MeshSlot::default();
    }
    let done = Written {
        written: missing.len(),
        kept: names.len() - missing.len(),
    };
    if !write_parts(&folder, &missing, scene, &go_on)? {
        return Ok(None);
    }
    let whole = persistence::stream_atomic(path, &go_on, |out| {
        persistence::write_journal_document(&skeleton, &parts, out)
    })?;
    if !whole {
        return Ok(None);
    }
    remove_unnamed(&folder, &names);
    Ok(Some(done))
}

/// Writes each `missing` mesh file (its path and its item's place in
/// `scene.items`), [`PART_WRITERS`] at a time; false when `go_on` called
/// one of them off.
fn write_parts(
    folder: &Path,
    missing: &[(PathBuf, usize)],
    scene: &Scene,
    go_on: &(impl Fn() -> bool + Sync),
) -> Result<bool> {
    use rayon::prelude::*;
    if missing.is_empty() {
        return Ok(true);
    }
    std::fs::create_dir_all(folder)
        .map_err(|e| format!("Cannot create {}: {e}", folder.display()))?;
    let write = |(file, at): &(PathBuf, usize)| {
        let mesh = &scene.items[*at].mesh;
        persistence::stream_atomic_unsynced(file, go_on, |out| {
            persistence::write_mesh_part(mesh, out)
        })
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(PART_WRITERS)
        .build()
        .map_err(|e| format!("Cannot start the journal's writers: {e}"))?;
    let whole: Result<Vec<bool>> = pool.install(|| missing.par_iter().map(write).collect());
    // One sync for the folder's entries, not one per file: scene b of the
    // huge-scene test (2,000 meshes) spent 19 s of its first journal in
    // per-file syncs. A mesh file torn by a power cut fails its checksum
    // when read; the small journal file written next is still synced.
    operandi_files::sync_folder(&missing[0].0);
    Ok(whole?.into_iter().all(|whole| whole))
}

/// Removes the mesh files in `folder` that the journal just written
/// doesn't name, and the folder once it is empty. Failures are left for
/// the next write: a leftover file costs disk, not correctness.
fn remove_unnamed(folder: &Path, names: &BTreeSet<String>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_part = path.extension().is_some_and(|e| e == PART_EXTENSION);
        let named = (path.file_name().and_then(|n| n.to_str())).is_some_and(|n| names.contains(n));
        if is_part && !named {
            let _ = std::fs::remove_file(path);
        }
    }
    if names.is_empty() {
        let _ = std::fs::remove_dir(folder);
    }
}

/// Reads the journal at `path`, whole or in parts.
pub fn load(path: &Path) -> Result<Scene> {
    let folder = parts_folder(path);
    persistence::load_journal_document(path, &|part| read_part(&folder, part))
}

/// The mesh in the file `part` names. The name must be a plain file name
/// of a mesh file: a journal is never trusted to point outside its folder.
fn read_part(folder: &Path, part: &JournalPart) -> Result<MeshSlot> {
    let name = Path::new(&part.file);
    let plain = name.file_name().is_some_and(|n| n == name.as_os_str())
        && name.extension().is_some_and(|e| e == PART_EXTENSION);
    if !plain {
        return Err("Invalid recovery journal: a mesh file's name isn't one".into());
    }
    let file = folder.join(name);
    let bytes = operandi_files::view_whole(&file, persistence::MAX_LOAD_BYTES).map_err(|e| {
        format!(
            "The recovery journal's mesh file {} is missing or unreadable: {e}",
            part.file
        )
    })?;
    persistence::read_mesh_part(bytes)
        .map_err(|e| format!("Invalid recovery journal mesh {}: {e}", part.file))
}

/// Removes the journal at `path` with its parts folder. A journal that
/// isn't there is not an error.
pub fn remove(path: &Path) {
    let _ = std::fs::remove_file(path);
    let _ = std::fs::remove_dir_all(parts_folder(path));
}

/// Moves the journal at `from` with its parts folder to `to` (a recovered
/// scene keeps the journal it was read from under its new name).
pub fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    let (old, new) = (parts_folder(from), parts_folder(to));
    if old.is_dir() {
        let _ = std::fs::remove_dir_all(&new);
        std::fs::rename(&old, &new)?;
    }
    std::fs::rename(from, to)
}

/// The bytes the journal at `path` takes on disk, its mesh files included.
pub fn bytes(path: &Path) -> u64 {
    let size = |p: &Path| std::fs::metadata(p).map_or(0, |m| m.len());
    let parts: u64 = std::fs::read_dir(parts_folder(path))
        .map(|entries| entries.flatten().map(|e| size(&e.path())).sum())
        .unwrap_or(0);
    size(path) + parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "operandi-journal-parts-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A flat grid of `n` by `n` quads.
    fn grid(n: usize) -> crate::Mesh {
        let mut mesh = crate::Mesh::default();
        for z in 0..=n {
            for x in 0..=n {
                mesh.vertices.push(DVec3::new(x as f64, 0., z as f64));
            }
        }
        let at = |x: usize, z: usize| (z * (n + 1) + x) as u32;
        let mut faces = Vec::new();
        for z in 0..n {
            for x in 0..n {
                faces.push(crate::Face {
                    vertices: vec![at(x, z), at(x, z + 1), at(x + 1, z + 1), at(x + 1, z)],
                    uv: None,
                    material: "Default".into(),
                    smooth: false,
                    part: None,
                    material_label: None,
                });
            }
        }
        mesh.faces = faces.into();
        mesh
    }

    /// Two big meshes (40 x 40 quads each) and a small one.
    fn scene() -> Scene {
        let mut scene = Scene::default();
        for n in [40, 40, 2] {
            scene.new_mesh().unwrap();
            scene.items.last_mut().unwrap().mesh = grid(n).into();
        }
        scene
    }

    fn part_files(path: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(parts_folder(path))
            .map(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    /// Big meshes go to files of their own, the small file stays small,
    /// and the journal reads back as the scene.
    #[test]
    fn a_journal_in_parts_reads_back_as_the_scene() {
        let path = folder("back").join("recovery.opscene");
        let scene = scene();
        let done = save(&path, &scene, || true).unwrap().unwrap();
        assert_eq!(
            done,
            Written {
                written: 2,
                kept: 0
            }
        );
        assert_eq!(part_files(&path).len(), 2);
        let whole = persistence::encode(&scene).unwrap().len() as u64;
        assert!(std::fs::metadata(&path).unwrap().len() * 4 < whole);
        assert_eq!(load(&path).unwrap(), scene);
        // A scene file reader refuses it instead of opening it emptied.
        assert!(persistence::load(&path).is_err());
    }

    /// Changing one mesh writes that mesh's file only and drops its old one.
    #[test]
    fn a_change_rewrites_only_the_changed_mesh() {
        let path = folder("change").join("recovery.opscene");
        let mut scene = scene();
        save(&path, &scene, || true).unwrap();
        let before = part_files(&path);
        let mut moved = grid(40);
        moved.vertices[0].y = 1.;
        scene.items[1].mesh = moved.into();
        let done = save(&path, &scene, || true).unwrap().unwrap();
        assert_eq!(
            done,
            Written {
                written: 1,
                kept: 1
            }
        );
        let after = part_files(&path);
        assert_eq!(after.len(), 2);
        assert_eq!(after.iter().filter(|n| before.contains(n)).count(), 1);
        assert_eq!(load(&path).unwrap(), scene);
    }

    /// Called off part way: the journal on disk is still the earlier scene.
    #[test]
    fn a_write_called_off_keeps_the_earlier_journal() {
        let path = folder("off").join("recovery.opscene");
        let mut scene = scene();
        save(&path, &scene, || true).unwrap();
        let earlier = scene.clone();
        scene.items[0].mesh = grid(41).into();
        let asked = std::sync::atomic::AtomicU32::new(0);
        let twice = || asked.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 2;
        assert_eq!(save(&path, &scene, twice).unwrap(), None);
        assert_eq!(load(&path).unwrap(), earlier);
    }

    /// A journal written whole (an older build's) reads the same way, and
    /// one whose mesh file is gone or names a path says so.
    #[test]
    fn whole_journals_read_and_broken_ones_are_refused() {
        let dir = folder("old");
        let scene = scene();
        let whole = dir.join("whole.opscene");
        persistence::save(&whole, &scene).unwrap();
        assert_eq!(load(&whole).unwrap(), scene);
        let path = dir.join("recovery.opscene");
        save(&path, &scene, || true).unwrap();
        let first = part_files(&path).remove(0);
        std::fs::remove_file(parts_folder(&path).join(first)).unwrap();
        assert!(load(&path).unwrap_err().contains("missing or unreadable"));
        let outside = JournalPart {
            item: 1,
            file: "../whole.opscene".into(),
        };
        assert!(read_part(&parts_folder(&path), &outside).is_err());
    }

    /// Mesh files are kept in blocks, and one written as plain JSON by
    /// the build before still reads.
    #[test]
    fn mesh_files_are_blocks_and_plain_ones_still_read() {
        let path = folder("blocks").join("recovery.opscene");
        let scene = scene();
        save(&path, &scene, || true).unwrap();
        let first = parts_folder(&path).join(part_files(&path).remove(0));
        assert!(std::fs::read(&first).unwrap().ends_with(b"OPBLOCK1"));
        assert_eq!(load(&path).unwrap(), scene);
        let big = scene
            .items
            .iter()
            .find(|i| i.mesh.polygon_count() >= PART_POLYGONS);
        let plain = serde_json::to_vec(&big.unwrap().mesh).unwrap();
        for name in part_files(&path) {
            std::fs::write(parts_folder(&path).join(name), &plain).unwrap();
        }
        assert_eq!(load(&path).unwrap(), scene);
    }

    /// Remove, rename and size take the parts folder along.
    #[test]
    fn remove_rename_and_size_cover_the_parts() {
        let dir = folder("move");
        let (a, b) = (dir.join("a.opscene"), dir.join("b.opscene"));
        let scene = scene();
        save(&a, &scene, || true).unwrap();
        assert!(bytes(&a) > std::fs::metadata(&a).unwrap().len());
        rename(&a, &b).unwrap();
        assert!(!a.exists() && !parts_folder(&a).exists());
        assert_eq!(load(&b).unwrap(), scene);
        remove(&b);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    }

    /// Many mesh files written at once, over and over: every save leaves
    /// every file it names, and reads back as the scene.
    #[test]
    fn many_parts_written_at_once_all_read_back() {
        const MESHES: usize = 48;
        const ROUNDS: usize = 12;
        let dir = folder("many");
        for round in 0..ROUNDS {
            let mut scene = Scene::default();
            for _ in 0..MESHES {
                scene.new_mesh().unwrap();
                scene.items.last_mut().unwrap().mesh = grid(33).into();
            }
            let path = dir.join(format!("recovery-{round}.opscene"));
            let done = save(&path, &scene, || true).unwrap().unwrap();
            assert_eq!(done.written, MESHES);
            assert_eq!(part_files(&path).len(), MESHES);
            assert_eq!(load(&path).unwrap(), scene);
        }
    }
}
