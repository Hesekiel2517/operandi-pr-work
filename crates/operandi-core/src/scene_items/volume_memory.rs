//! Volumes that are still in memory, read instead of their `.vdb` file.
//!
//! Simulated smoke reaches the viewport as `.vdb` files
//! (physics_smoke_output.rs), and reading a frame back (unzipping and
//! parsing the tree) took 0.5 to 2.5 s, which held playback at a few
//! smoke frames a second while drawing could do sixty. The simulation
//! still holds those frames, so whoever writes such a file can register
//! where its voxels live; [`crate::volume_bricks::load`] asks here first
//! and reads the file only when nothing is registered for the path or the
//! source has the frame no more.
//!
//! The voxels from memory must give the same bricks as the file: the
//! tests in volume_bricks.rs compare the two.
use glam::DVec3;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

/// A volume as plain voxel arrays: what a `.vdb` file written by
/// [`crate::vdb_write::write_vdb`] with a background of 0 holds.
#[derive(Clone, Debug, PartialEq)]
pub struct DenseVolume {
    /// Voxels along x, y and z; every grid is x fastest, then y, then z.
    pub dims: [u32; 3],
    /// Voxel (0, 0, 0)'s corner, as `write_vdb`'s `origin`.
    pub origin: DVec3,
    pub voxel_size: f64,
    /// The grids by name, each `dims` voxels long.
    pub grids: Vec<(String, Vec<f32>)>,
    /// Leaves with no voxel further than this from 0 are left out, as
    /// `write_vdb`'s `cutoff`.
    pub cutoff: f32,
}

/// Hands a registered path's voxels, or `None` when it has them no more
/// (the file is read then).
pub type Source = Arc<dyn Fn() -> Option<DenseVolume> + Send + Sync>;

static SOURCES: LazyLock<Mutex<HashMap<PathBuf, Source>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn sources() -> std::sync::MutexGuard<'static, HashMap<PathBuf, Source>> {
    SOURCES.lock().unwrap_or_else(|e| e.into_inner())
}

/// From now on `path` is read from `source`.
pub fn serve(path: PathBuf, source: Source) {
    sources().insert(path, source);
}

/// Every path in `folder` is read from its file again.
pub fn forget_folder(folder: &Path) {
    sources().retain(|path, _| !path.starts_with(folder));
}

/// `path`'s voxels from its source, if it has one that still has them.
/// The source runs outside the registry's lock, so a slow one holds no
/// other path's read.
pub fn voxels(path: &Path) -> Option<DenseVolume> {
    let source = sources().get(path).cloned()?;
    source()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vdb_write::{DenseGrid, write_vdb};
    use crate::volume_bricks::{LoadOptions, load};

    /// Smoke-like grids on a box that isn't a whole number of leaves, with
    /// empty leaves, values just under and over the cutoff, and a NaN.
    fn volume() -> DenseVolume {
        let dims = [21u32, 13, 30];
        let n = dims.iter().map(|&d| d as usize).product::<usize>();
        let wave = |i: usize, k: f32| {
            let (x, y, z) = (i % 21, (i / 21) % 13, i / (21 * 13));
            if z > 20 || x < 3 {
                return 0.0;
            }
            ((x as f32 * k).sin() * (y as f32 * 0.7).cos() + (z as f32 * 0.3).sin()).max(0.0)
        };
        let mut density: Vec<f32> = (0..n).map(|i| wave(i, 0.5)).collect();
        density[n - 1] = 5e-5;
        density[n - 2] = 2e-4;
        density[7] = f32::NAN;
        let temperature: Vec<f32> = (0..n).map(|i| 300.0 * wave(i, 0.9)).collect();
        let flame: Vec<f32> = (0..n).map(|i| wave(i, 1.3) * 0.2).collect();
        DenseVolume {
            dims,
            origin: DVec3::new(-1.25, 0.5, 3.0),
            voxel_size: 0.07,
            grids: vec![
                ("density".into(), density),
                ("temperature".into(), temperature),
                ("flame".into(), flame),
                ("fuel".into(), vec![0.0; n]),
            ],
            cutoff: 1e-4,
        }
    }

    fn write(volume: &DenseVolume, path: &Path) {
        let grids: Vec<DenseGrid> = (volume.grids.iter())
            .map(|(name, values)| DenseGrid {
                name,
                dims: volume.dims,
                values,
                background: 0.0,
            })
            .collect();
        let at = (volume.origin, volume.voxel_size, volume.cutoff);
        write_vdb(path, at.0, at.1, &grids, at.2).unwrap();
    }

    #[test]
    fn voxels_from_memory_give_the_bricks_their_file_gives() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("smoke.0001.vdb");
        let held = dir.path().join("held").join("smoke.0001.vdb");
        let v = volume();
        write(&v, &file);
        serve(held.clone(), Arc::new(move || Some(v.clone())));
        let options = [
            LoadOptions::default(),
            LoadOptions {
                temperature_grid: "flame".into(),
                cutoff: 0.3,
                ..LoadOptions::default()
            },
            LoadOptions {
                density_grid: "Temperature".into(),
                ..LoadOptions::default()
            },
            // Small enough that every 2nd voxel is read.
            LoadOptions {
                max_bytes: 20 * 512 * 4,
                ..LoadOptions::default()
            },
        ];
        for o in &options {
            assert_eq!(load(&held, o), load(&file, o), "{o:?}");
        }
        let wrong = LoadOptions {
            density_grid: "smoke".into(),
            ..LoadOptions::default()
        };
        assert_eq!(load(&held, &wrong), load(&file, &wrong));
        assert!(load(&held, &wrong).is_err());
        forget_folder(&dir.path().join("held"));
        assert!(load(&held, &LoadOptions::default()).is_err(), "no file");
    }

    #[test]
    fn a_source_that_has_the_voxels_no_more_reads_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("smoke.0002.vdb");
        write(&volume(), &file);
        serve(file.clone(), Arc::new(|| None));
        let o = LoadOptions::default();
        assert!(load(&file, &o).is_ok());
    }
}
