//! Smoke frames out to `.vdb` files (physics stage 9): the runtime writes
//! each frame it shows into a folder per domain and simulation, so the
//! domain's VDB Volume reads it like any cache (`physics_smoke::with_smoke`),
//! and Export VDB writes every simulated frame for other programs.
use std::path::{Path, PathBuf};

use glam::DVec3;
use operandi_physics as op;

use crate::Result;
use crate::vdb_write::{DenseGrid, write_vdb};

/// Voxels below this count as empty in the written files.
const CUTOFF: f32 = 1.0e-4;

/// Writes `frame` to `path`, its voxels placed relative to `item_origin`
/// (the domain item's world position), so the file sits in the item's
/// own space.
pub(crate) fn write_frame(frame: &op::SmokeFrame, item_origin: DVec3, path: &Path) -> Result<()> {
    let dims = frame.active_dims();
    let vs = f64::from(frame.voxel_size);
    let near = DVec3::from_array(frame.origin.map(f64::from))
        + DVec3::new(
            f64::from(frame.active_min[0]),
            f64::from(frame.active_min[1]),
            f64::from(frame.active_min[2]),
        ) * vs;
    let grids = [
        DenseGrid {
            name: "density",
            dims,
            values: &frame.density,
            background: 0.0,
        },
        DenseGrid {
            name: "temperature",
            dims,
            values: &frame.temperature,
            background: 0.0,
        },
        DenseGrid {
            name: "flame",
            dims,
            values: &frame.flame,
            background: 0.0,
        },
        DenseGrid {
            name: "fuel",
            dims,
            values: &frame.fuel,
            background: 0.0,
        },
    ];
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)
            .map_err(|e| format!("Can't make {}: {e}", folder.display()))?;
    }
    write_vdb(path, near - item_origin, vs, &grids, CUTOFF)
}

/// The file of `frame` in `folder`: `<stem>.0042.vdb`.
pub(crate) fn frame_file(folder: &Path, stem: &str, frame: i32) -> PathBuf {
    folder.join(format!("{stem}.{frame:04}.vdb"))
}

/// The folder the runtime writes a domain's frames to while showing them:
/// one per process, simulation setup and domain, under the system's
/// temporary folder.
pub(crate) fn runtime_folder(setup_hash: u64, domain: u64) -> PathBuf {
    std::env::temp_dir()
        .join(format!("operandi-smoke-{}", std::process::id()))
        .join(format!("{setup_hash:016x}-{domain}"))
}
