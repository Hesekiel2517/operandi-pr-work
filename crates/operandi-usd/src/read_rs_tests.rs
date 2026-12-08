//! The pure-Rust reader (read_rs.rs, #231) against the fixtures, and, with
//! the C++ bridge built in too, against the C++ reader file by file.
//!
//! - `every_fixture_reads_and_imports` runs anywhere `usd-reader-rs` builds
//!   (Linux and Windows included): each fixture reads and becomes a scene.
//! - `the_two_readers_agree_on_the_fixtures` (needs `usd` as well) reads
//!   each fixture with both readers and compares their descriptions, with
//!   every buffer decoded and numbers compared to 1e-5.
//! - `the_two_readers_agree_on_the_samples` (ignored) does the same over a
//!   folder of public samples: OPERANDI_USD_SAMPLES=<folder>.
use crate::read_rs;
#[cfg(feature = "usd")]
use serde_json::Value as J;
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/usd")
}

/// Every .usd, .usda, .usdc and .usdz below `dir`, sorted.
fn usd_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| matches!(x, "usd" | "usda" | "usdc" | "usdz"))
            {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

#[cfg(feature = "usd")]
/// The description with each buffer reference replaced by its values.
pub(crate) fn decoded(json: &J, buffers: &[Vec<u8>]) -> J {
    match json {
        J::Object(m) => {
            if let (Some(J::Number(b)), Some(J::String(ty)), Some(J::Number(_))) =
                (m.get("buffer"), m.get("type"), m.get("count"))
                && m.len() == 3
            {
                let bytes = &buffers[b.as_u64().unwrap_or(0) as usize];
                let values: Vec<J> = match ty.as_str() {
                    "i32" => bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|c| J::from(i32::from_ne_bytes(*c)))
                        .collect(),
                    "f64" => bytes
                        .as_chunks::<8>()
                        .0
                        .iter()
                        .map(|c| J::from(f64::from_ne_bytes(*c)))
                        .collect(),
                    _ => bytes
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|c| J::from(f32::from_ne_bytes(*c) as f64))
                        .collect(),
                };
                return J::Array(values);
            }
            J::Object(
                m.iter()
                    .map(|(k, v)| (k.clone(), decoded(v, buffers)))
                    .collect(),
            )
        }
        J::Array(a) => J::Array(a.iter().map(|v| decoded(v, buffers)).collect()),
        other => other.clone(),
    }
}

#[cfg(feature = "usd")]
/// The first few places where `a` and `b` differ, as "path: a vs b".
pub(crate) fn differences(a: &J, b: &J, at: &str, out: &mut Vec<String>) {
    if out.len() >= 20 {
        return;
    }
    match (a, b) {
        (J::Object(x), J::Object(y)) => {
            for k in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) {
                let path = format!("{at}.{k}");
                match (x.get(k), y.get(k)) {
                    (Some(p), Some(q)) => differences(p, q, &path, out),
                    (p, q) => out.push(format!("{path}: {} vs {}", short(p), short(q))),
                }
            }
        }
        (J::Array(x), J::Array(y)) => {
            if x.len() != y.len() {
                out.push(format!("{at}: {} items vs {}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                differences(p, q, &format!("{at}[{i}]"), out);
            }
        }
        (J::Number(x), J::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(0.0), y.as_f64().unwrap_or(0.0));
            if (x - y).abs() > 1e-5 * x.abs().max(y.abs()).max(1.0) {
                out.push(format!("{at}: {x} vs {y}"));
            }
        }
        // Material input values are numbers as text ("0.5, 1"): compare
        // them as numbers too.
        (J::String(x), J::String(y)) if x != y => {
            let nums = |s: &str| -> Option<Vec<f64>> {
                s.split(", ").map(|p| p.parse::<f64>().ok()).collect()
            };
            match (nums(x), nums(y)) {
                (Some(p), Some(q))
                    if p.len() == q.len()
                        && p.iter().zip(&q).all(|(p, q)| {
                            (p - q).abs() <= 1e-5 * p.abs().max(q.abs()).max(1.0)
                        }) => {}
                _ => out.push(format!("{at}: {x:?} vs {y:?}")),
            }
        }
        _ if a != b => out.push(format!("{at}: {} vs {}", short(Some(a)), short(Some(b)))),
        _ => {}
    }
}

#[cfg(feature = "usd")]
fn short(v: Option<&J>) -> String {
    match v {
        None => "(absent)".into(),
        Some(v) => {
            let s = v.to_string();
            if s.len() > 80 {
                format!("{}…", &s[..s.floor_char_boundary(80)])
            } else {
                s
            }
        }
    }
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            copy_dir(&p, &to.join(e.file_name()));
        } else {
            std::fs::copy(&p, to.join(e.file_name())).unwrap();
        }
    }
}

#[test]
fn every_fixture_reads_and_imports() {
    // A copy, as imports write pictures out of a .usdz next to the file.
    let copy =
        std::env::temp_dir().join(format!("operandi-read-rs-fixtures-{}", std::process::id()));
    copy_dir(&fixtures(), &copy);
    let files = usd_files(&copy);
    assert!(
        files.len() >= 10,
        "fixtures/usd has {} USD files",
        files.len()
    );
    for path in files {
        // A sublayer holding only overs isn't a scene of its own.
        if path.ends_with("origins/layout.usda") {
            continue;
        }
        let stage = read_rs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(!stage.prims.is_empty(), "{}: no prims", path.display());
        crate::import::build(&stage, &path, &Default::default(), &crate::FileAssets)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    }
    let _ = std::fs::remove_dir_all(copy);
}

#[test]
fn a_usdz_reads_with_its_pictures() {
    let path = fixtures().join("usd_t1/usd_t1.usdz");
    let stage = read_rs::read(&path).unwrap();
    let packaged: Vec<&str> = stage
        .materials
        .iter()
        .flat_map(|m| &m.nodes)
        .flat_map(|n| &n.inputs)
        .filter_map(|i| i.resolved.as_deref())
        .filter(|r| r.contains(".usdz["))
        .collect();
    assert!(!packaged.is_empty(), "pictures resolve inside the package");
    let out = std::env::temp_dir().join(format!("operandi-read-rs-{}.png", std::process::id()));
    read_rs::copy_asset(packaged[0], &out).unwrap();
    assert!(
        image::image_dimensions(&out).is_ok(),
        "{} is a picture",
        packaged[0]
    );
    let _ = std::fs::remove_file(out);
}

/// `json` without its "trs" fields. OpenUSD's common-API read gives zero
/// angles and unit scale for double-precision rotate and scale ops (what
/// Operandi writes), where the Rust reader reads them as written; the
/// importer only uses "trs" when it rebuilds "local", which both readers
/// still have to agree on.
#[cfg(feature = "usd")]
fn without_trs(json: J) -> J {
    match json {
        J::Object(m) => J::Object(
            m.into_iter()
                .filter(|(k, _)| k != "trs")
                .map(|(k, v)| (k, without_trs(v)))
                .collect(),
        ),
        J::Array(a) => J::Array(a.into_iter().map(without_trs).collect()),
        other => other,
    }
}

/// Both readers on one file: the differences, or why one failed.
#[cfg(feature = "usd")]
fn compare(path: &Path) -> Result<Vec<String>, String> {
    let (cj, cb) = crate::ffi::read_raw(path).map_err(|e| format!("C++: {e}"))?;
    let cj: J = serde_json::from_str(&cj).map_err(|e| e.to_string())?;
    let (rj, rb) = read_rs::read_raw(path).map_err(|e| format!("Rust: {e}"))?;
    let mut out = Vec::new();
    differences(
        &without_trs(decoded(&cj, &cb)),
        &without_trs(decoded(&rj, &rb)),
        "",
        &mut out,
    );
    Ok(out)
}

#[cfg(feature = "usd")]
#[test]
fn the_two_readers_agree_on_the_fixtures() {
    let mut report = String::new();
    for path in usd_files(&fixtures()) {
        match compare(&path) {
            Ok(d) if d.is_empty() => {}
            Ok(d) => report += &format!("\n{}:\n  {}", path.display(), d.join("\n  ")),
            Err(e) => report += &format!("\n{}: {e}", path.display()),
        }
    }
    assert!(report.is_empty(), "the readers differ:{report}");
}

#[cfg(feature = "usd")]
#[test]
#[ignore = "OPERANDI_USD_SAMPLES=<folder> cargo test -p operandi-usd --features usd,usd-reader-rs --release the_two_readers_agree_on_the_samples -- --ignored --nocapture"]
fn the_two_readers_agree_on_the_samples() {
    let dir = std::env::var("OPERANDI_USD_SAMPLES").expect("OPERANDI_USD_SAMPLES");
    let (mut same, mut differ, mut failed) = (0, 0, 0);
    let (mut cpp_time, mut rust_time) = (0.0, 0.0);
    for path in usd_files(Path::new(&dir)) {
        let t = std::time::Instant::now();
        let c = crate::ffi::read_raw(&path);
        cpp_time += t.elapsed().as_secs_f64();
        let t = std::time::Instant::now();
        let r = read_rs::read_raw(&path);
        rust_time += t.elapsed().as_secs_f64();
        match (c, r) {
            (Err(_), Err(_)) => same += 1,
            (Ok(_), Ok(_)) => match compare(&path) {
                Ok(d) if d.is_empty() => same += 1,
                Ok(d) => {
                    differ += 1;
                    println!("DIFFER {}\n  {}", path.display(), d.join("\n  "));
                }
                Err(e) => {
                    failed += 1;
                    println!("FAILED {}: {e}", path.display());
                }
            },
            (c, r) => {
                failed += 1;
                println!(
                    "ONE FAILED {}: C++ {:?} / Rust {:?}",
                    path.display(),
                    c.err(),
                    r.err()
                );
            }
        }
    }
    println!(
        "same {same}, differ {differ}, failed {failed}; reading took C++ {cpp_time:.1} s, Rust {rust_time:.1} s"
    );
}

#[test]
#[ignore = "OPERANDI_USD_SAMPLES=<folder> cargo test -p operandi-usd --features usd-reader-rs --release every_sample_imports -- --ignored --nocapture"]
fn every_sample_imports() {
    let dir = std::env::var("OPERANDI_USD_SAMPLES").expect("OPERANDI_USD_SAMPLES");
    let (mut ok, mut failed) = (0, 0);
    let t = std::time::Instant::now();
    for path in usd_files(Path::new(&dir)) {
        let result = read_rs::read(&path)
            .map_err(|e| e.to_string())
            .and_then(|stage| {
                crate::import::build(&stage, &path, &Default::default(), &crate::FileAssets)
                    .map_err(|e| e.to_string())
            });
        match result {
            Ok(_) => ok += 1,
            Err(e) => {
                failed += 1;
                println!("FAILED {}: {e}", path.display());
            }
        }
    }
    println!(
        "imported {ok}, failed {failed}, {:.1} s",
        t.elapsed().as_secs_f64()
    );
}

#[test]
fn an_x_up_axis_is_passed_on_as_written() {
    let path =
        std::env::temp_dir().join(format!("operandi-read-rs-up-x-{}.usda", std::process::id()));
    std::fs::write(
        &path,
        "#usda 1.0\n(\n    upAxis = \"X\"\n)\n\ndef Xform \"A\"\n{\n}\n",
    )
    .unwrap();
    let stage = read_rs::read(&path).unwrap();
    let _ = std::fs::remove_file(&path);
    assert_eq!(stage.up_axis, "X", "the C++ reader says X too");
}

#[test]
fn a_graphs_connections_without_values_are_read() {
    let stage = read_rs::read(&fixtures().join("graph_connections.usda")).unwrap();
    let m = &stage.materials[0];
    assert_eq!(m.graph_terminal, "surface");
    let multiply = m.graph.iter().find(|p| p.path == "Multiply").unwrap();
    let in1 = multiply.inputs.iter().find(|i| i.name == "in1").unwrap();
    assert_eq!(in1.source.as_ref().map(|s| s.path.as_str()), Some("Noise"));
}

/// A file opened through a symlinked folder keeps that folder in its
/// pictures' paths, as the C++ reader does (macOS's temporary folder is
/// such a link).
#[cfg(unix)]
#[test]
fn pictures_keep_the_folder_the_file_was_opened_through() {
    let base = std::env::temp_dir().join(format!("operandi-read-rs-link-{}", std::process::id()));
    let (real, link) = (base.join("real"), base.join("link"));
    std::fs::create_dir_all(&real).unwrap();
    std::fs::copy(fixtures().join("usd_t1/usd_t1.usdc"), real.join("t1.usdc")).unwrap();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let stage = read_rs::read(&link.join("t1.usdc")).unwrap();
    let _ = std::fs::remove_dir_all(&base);
    let anchored: Vec<&str> = stage
        .materials
        .iter()
        .flat_map(|m| &m.nodes)
        .flat_map(|n| &n.inputs)
        .filter_map(|i| i.anchored.as_deref())
        .filter(|a| !a.is_empty())
        .collect();
    assert!(!anchored.is_empty());
    let link = link.to_string_lossy();
    for a in anchored {
        assert!(a.starts_with(link.as_ref()), "{a}");
    }
}

/// A file opened through `..` reports picture paths with the `..` folded
/// away, as OpenUSD's own reader does.
#[test]
fn pictures_fold_dot_dot_out_of_the_opened_path() {
    let path = fixtures().join("usd_t1/usd_t1.usdc");
    assert!(path.to_string_lossy().contains(".."));
    let stage = read_rs::read(&path).unwrap();
    let anchored: Vec<&str> = stage
        .materials
        .iter()
        .flat_map(|m| &m.nodes)
        .flat_map(|n| &n.inputs)
        .filter_map(|i| i.anchored.as_deref())
        .filter(|a| !a.is_empty())
        .collect();
    assert!(!anchored.is_empty());
    for a in anchored {
        assert!(!a.contains("/../"), "{a}");
    }
}
