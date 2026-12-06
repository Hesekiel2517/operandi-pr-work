//! The headless runner: a setup file (JSON `SimSetup`) in, a `.opsim`
//! cache and a `.usda` with transform time samples out. The binary
//! `operandi-physics-run` is a thin wrapper around [`run`], so the tests run
//! the same code.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use crate::error::{PhysicsError, Result};
use crate::opsim::SaveReport;
use crate::results::Progress;
use crate::setup::SimSetup;
use crate::simulation::Simulation;

/// The key the runner files its one solver under in the `.opsim`.
pub const RUNNER_SOLVER_KEY: u64 = 0;

/// What a run wrote.
#[derive(Clone, Debug)]
pub struct RunReport {
    pub opsim: PathBuf,
    pub usda: PathBuf,
    pub frames: usize,
    pub save: SaveReport,
}

/// Simulates the setup in `setup_path` over its whole range and writes
/// `<stem>.opsim` and `<stem>.usda` into `out_dir`.
pub fn run(
    setup_path: &Path,
    out_dir: &Path,
    on_progress: impl FnMut(Progress),
) -> Result<RunReport> {
    let text = std::fs::read_to_string(setup_path)?;
    let setup: SimSetup = serde_json::from_str(&text)
        .map_err(|e| PhysicsError::InvalidSetup(format!("{}: {e}", setup_path.display())))?;
    let mut sim = Simulation::new(setup)?;
    let end = sim.setup().settings.frame_end;
    sim.advance_to(end, &AtomicBool::new(false), on_progress)?;

    let stem = setup_path
        .file_stem()
        .map_or_else(|| "simulation".into(), |s| s.to_string_lossy().into_owned());
    std::fs::create_dir_all(out_dir)?;
    let opsim = out_dir.join(format!("{stem}.opsim"));
    let usda = out_dir.join(format!("{stem}.usda"));
    let save = sim.save(&opsim, RUNNER_SOLVER_KEY)?;
    std::fs::write(&usda, sim.to_usda())?;
    Ok(RunReport {
        opsim,
        usda,
        frames: sim.cache_status().valid_count(),
        save,
    })
}
