//! operandi-physics-run: simulate a setup file without the app.
//!
//!   operandi-physics-run <setup.json> [out-dir]
//!
//! Writes <stem>.opsim and <stem>.usda into out-dir (default: next to the
//! setup file). Open the .usda in Operandi (File > Import) to watch it.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use operandi_physics::{Outcome, runner};

/// Print progress every this many frames.
const PROGRESS_EVERY_FRAMES: u32 = 25;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(setup) = args.first().map(PathBuf::from) else {
        eprintln!("usage: operandi-physics-run <setup.json> [out-dir]");
        return ExitCode::from(2);
    };
    let out_dir = args.get(1).map(PathBuf::from).unwrap_or_else(|| {
        setup
            .parent()
            .map_or_else(|| Path::new(".").into(), Path::to_path_buf)
    });
    let report = runner::run(&setup, &out_dir, |p| {
        if p.outcome == Outcome::Running && p.done % PROGRESS_EVERY_FRAMES == 0 {
            eprintln!("{} frames done, {} left", p.done, p.left);
        }
    });
    match report {
        Ok(r) => {
            println!("{} valid frames", r.frames);
            println!("cache: {} ({} bytes)", r.opsim.display(), r.save.bytes);
            println!("motion: {}", r.usda.display());
            if r.save.size_warning {
                eprintln!("warning: the cache is over 2 GB");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
