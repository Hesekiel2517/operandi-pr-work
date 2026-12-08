//! With the `python` feature, makes a development build run without any
//! setup beyond having the Python PyO3 linked against:
//!
//! - Records where that Python keeps its standard library
//!   (`sys.base_prefix`), so the build finds it without a bundled copy.
//!   The app bundle's own copy (Contents/Resources/python) wins at run time
//!   (embed.rs).
//! - Windows: copies that Python's DLLs (`python313.dll`, `python3.dll`)
//!   next to the programs Cargo builds. Windows looks for a program's DLLs
//!   beside it and on PATH, and the Python installer leaves its folder off
//!   PATH by default, so without the copy Operandi wouldn't start at all
//!   ("python313.dll was not found", Steve 2026-12-01).
//! - Linux: exports the library folder (`DEP_OPERANDI_PYTHON_LIB_DIR`) so
//!   operandi-app's build.rs adds it to the program's rpath; a Python
//!   outside the system folders (python-build-standalone, pyenv, uv) isn't
//!   on the loader's path either. macOS needs nothing: the library names its
//!   own absolute path.
//!
//! Which Python is PyO3's own answer (PYO3_CONFIG_FILE, PYO3_PYTHON, else
//! the python on PATH), the same one operandi-usd's build.rs links first.
use std::path::{Path, PathBuf};

/// Folders from OUT_DIR (`<target>/<profile>/build/<crate>-<hash>/out`) up
/// to the profile folder that holds the built programs.
const OUT_DIR_TO_PROFILE_DIR: usize = 3;

fn main() {
    println!("cargo:rerun-if-env-changed=PYO3_PYTHON");
    println!("cargo:rerun-if-env-changed=PYO3_CONFIG_FILE");
    println!("cargo:rerun-if-env-changed=OPERANDI_PYTHON_BUILD_HOME");
    if std::env::var_os("CARGO_FEATURE_PYTHON").is_none() {
        return;
    }
    let config = linked_python();
    let home = std::env::var("OPERANDI_PYTHON_BUILD_HOME")
        .ok()
        .or_else(|| config.as_ref().and_then(|c| base_prefix(&c.executable)));
    if let Some(home) = &home {
        println!("cargo:rustc-env=OPERANDI_PYTHON_BUILD_HOME={home}");
    }
    let Some(config) = config else { return };
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("windows") => copy_windows_dlls(&config, home.as_deref()),
        Ok("linux") => {
            if let Some(dir) = &config.lib_dir {
                println!("cargo:lib_dir={dir}");
                // This crate's own tests.
                println!("cargo:rustc-link-arg=-Wl,-rpath,{dir}");
            }
        }
        _ => {}
    }
}

/// What PyO3's build config says about the Python it links.
struct LinkedPython {
    executable: String,
    lib_name: Option<String>,
    lib_dir: Option<String>,
}

#[cfg(not(feature = "python"))]
fn linked_python() -> Option<LinkedPython> {
    None
}

#[cfg(feature = "python")]
fn linked_python() -> Option<LinkedPython> {
    let config = pyo3_build_config::get();
    let executable = config
        .executable()
        .map(str::to_owned)
        .or_else(|| std::env::var("PYO3_PYTHON").ok())?;
    Some(LinkedPython {
        executable,
        lib_name: config.lib_name().map(str::to_owned),
        lib_dir: config.lib_dir().map(str::to_owned),
    })
}

/// `sys.base_prefix` of `python`: where its standard library lives.
fn base_prefix(python: &str) -> Option<String> {
    let out = std::process::Command::new(python)
        .args(["-c", "import sys; print(sys.base_prefix)"])
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

/// Copies `python3XY.dll` and `python3.dll` beside the built programs and
/// test programs (`deps/`). The DLLs sit in the Python's own folder
/// (`base_prefix`); the import library PyO3 links is in its `libs` folder.
fn copy_windows_dlls(config: &LinkedPython, home: Option<&str>) {
    let Some(lib_name) = config.lib_name.as_deref() else {
        return;
    };
    let search: Vec<PathBuf> = home
        .map(PathBuf::from)
        .into_iter()
        .chain(
            config
                .lib_dir
                .as_deref()
                .and_then(|d| Path::new(d).parent())
                .map(Path::to_path_buf),
        )
        .collect();
    let Some(dll) = search
        .iter()
        .map(|d| d.join(format!("{lib_name}.dll")))
        .find(|p| p.is_file())
    else {
        println!(
            "cargo:warning=Python scripting: {lib_name}.dll not found in {search:?}. \
             Put that Python's folder on PATH or Operandi won't start (docs/BUILDING.md)."
        );
        return;
    };
    let Some(profile_dir) = profile_dir() else {
        return;
    };
    let stable_abi = dll.with_file_name("python3.dll");
    for dest in [profile_dir.clone(), profile_dir.join("deps")] {
        for file in [&dll, &stable_abi] {
            copy_if_changed(file, &dest);
        }
    }
}

/// The folder Cargo puts this build's programs in, worked out from OUT_DIR.
/// None (with a warning) when Cargo's build-dir setting moved OUT_DIR away
/// from the programs, where this guess would be wrong.
fn profile_dir() -> Option<PathBuf> {
    let out = PathBuf::from(std::env::var_os("OUT_DIR")?);
    let dir = out.ancestors().nth(OUT_DIR_TO_PROFILE_DIR)?.to_path_buf();
    if dir.join("build").is_dir() && dir.join("deps").is_dir() {
        Some(dir)
    } else {
        println!(
            "cargo:warning=Python scripting: couldn't find the build output folder to copy \
             Python's DLLs into. Put that Python's folder on PATH (docs/BUILDING.md)."
        );
        None
    }
}

/// Copies `file` into `dir` unless an identical-size copy is already there
/// (a running Operandi keeps its DLL locked, so don't rewrite it each build).
fn copy_if_changed(file: &Path, dir: &Path) {
    let (Some(name), Ok(meta)) = (file.file_name(), file.metadata()) else {
        return;
    };
    let dest = dir.join(name);
    if dest.metadata().is_ok_and(|d| d.len() == meta.len()) {
        return;
    }
    if let Err(e) = std::fs::create_dir_all(dir).and_then(|()| std::fs::copy(file, &dest)) {
        println!("cargo:warning=Python scripting: couldn't copy {name:?} to {dir:?}: {e}");
    }
}
