//! Links liboperandi_usd when the `usd` feature is on.
//!
//! The library comes from scripts/build-usd.sh, which installs it (with
//! OpenUSD and the libraries it loads) under development/usd/install/lib.
//! OPERANDI_USD_LIB_DIR overrides that.
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-env-changed=OPERANDI_USD_LIB_DIR");
    if std::env::var_os("CARGO_FEATURE_USD").is_none() {
        return;
    }
    let dir = std::env::var_os("OPERANDI_USD_LIB_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../development/usd/install/lib")
        });
    let dir = dir.canonicalize().unwrap_or_else(|_| {
        panic!(
            "USD library folder {} not found: run scripts/build-usd.sh \
             or set OPERANDI_USD_LIB_DIR",
            dir.display()
        )
    });
    println!("cargo:rustc-link-search=native={}", dir.display());
    // With Python scripting (`python`): the bridge carries the static
    // Python OpenUSD needs and exports its symbols, so the app's own
    // libpython must come first on the link line. The macOS linker binds
    // each of the app's Python calls to the first library on the line that
    // exports it; with the bridge first, PyO3 starts the bridge's Python (a
    // different build, maybe a different version) with our Python's home,
    // and it fails: "Failed to import encodings module". OpenUSD and
    // extension modules, which look Python up by name, find the first one
    // too. One interpreter: ours.
    //
    // Which libpython is PyO3's own answer (its config, whatever chose it:
    // PYO3_CONFIG_FILE, PYO3_PYTHON or the python3 on PATH). Before
    // 2026-11-30 this read only PYO3_CONFIG_FILE, so builds with any other
    // Python linked the bridge first and Python failed to start.
    #[cfg(feature = "python")]
    if let Some((lib, name)) = python_lib() {
        println!("cargo:rustc-link-search=native={}", lib.display());
        println!("cargo:rustc-link-lib=dylib={name}");
    }
    println!("cargo:rustc-link-lib=dylib=operandi_usd");
    // Lets this crate's own tests find the library at run time;
    // operandi-app reads `root` (DEP_OPERANDI_USD_ROOT) to do the same.
    if !cfg!(windows) {
        println!("cargo:rustc-link-arg=-Wl,-rpath,{}", dir.display());
    }
    println!("cargo:root={}", dir.display());
}

/// The libpython PyO3 links against: its folder and name.
#[cfg(feature = "python")]
fn python_lib() -> Option<(PathBuf, String)> {
    let config = pyo3_build_config::get();
    if !config.shared() {
        return None;
    }
    Some((
        PathBuf::from(config.lib_dir()?),
        config.lib_name()?.to_owned(),
    ))
}
