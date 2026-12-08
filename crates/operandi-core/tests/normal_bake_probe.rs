//! Probe (Jason 2026-12-06, "see how it would improve things"): how many of
//! an OBJ file's `vn` normals Operandi could work out itself, so they need
//! not be kept per polygon corner. Read-only; nothing is built yet.
//!
//! `OPERANDI_PROBE_OBJ=<file.obj> cargo test --release --workspace
//! normal_bake_probe -- --ignored --nocapture`
//!
//! For every mesh with a Surface Normal map it asks, at two tolerances:
//! - **shape**: do the file's normals equal Operandi's own shading with no
//!   map (the scene's smoothing angle and `s` groups)? Then the map could
//!   simply be dropped.
//! - **hard edges**: mark every edge where the file's normals split as
//!   hard (VN-9), rebuild the normals from those edges (VN-1) with each
//!   weighting; do they come back? Then the map could be stored as hard
//!   edges.
//! - **per point**: how many corners share their point's one normal (a
//!   normal per point plus the split corners would then do).
//!
//! A mesh qualifies only when every corner matches. Bytes are the
//! in-memory map (one `NormalRow` per polygon) the mesh would free.
use operandi_core::interchange::{self, IMPORTED_NORMAL_MAP};
use operandi_core::shading::{SmoothingSettings, mesh_corner_normals};
use operandi_core::vertex_normals::{self, NormalOptions};
use operandi_core::*;
use rayon::prelude::*;
use std::time::Instant;

/// Angles a rebuilt normal may differ by and still count as the same:
/// 0.1° (exact up to the file's printed digits) and 1° (no visible
/// difference in shading).
const TOLERANCES_DEG: [f64; 2] = [0.1, 1.0];

/// The ways a rebuilt normal is compared: Operandi's shape shading, and
/// hard edges with each weighting.
const WAYS: [&str; 6] = [
    "shape (smoothing angle + s groups)",
    "hard edges, VN default weighting",
    "hard edges, plain average",
    "hard edges, area weighted",
    "hard edges, angle weighted",
    "hard edges, area x angle",
];

/// One mesh's findings.
#[derive(Default, Clone)]
struct Found {
    meshes: usize,
    polygons: usize,
    corners: usize,
    /// Corners the file gives no normal.
    corners_without: usize,
    /// Per way and tolerance: corners matching, and whole meshes matching
    /// (with their polygons).
    corners_match: [[usize; 2]; WAYS.len()],
    meshes_match: [[usize; 2]; WAYS.len()],
    polygons_match: [[usize; 2]; WAYS.len()],
    hard_edges: usize,
    points: usize,
    /// Corners whose point has more than one normal (at 0.1°).
    split_corners: usize,
    seconds: f64,
}

impl Found {
    fn add(&mut self, o: &Found) {
        self.meshes += o.meshes;
        self.polygons += o.polygons;
        self.corners += o.corners;
        self.corners_without += o.corners_without;
        for w in 0..WAYS.len() {
            for t in 0..2 {
                self.corners_match[w][t] += o.corners_match[w][t];
                self.meshes_match[w][t] += o.meshes_match[w][t];
                self.polygons_match[w][t] += o.polygons_match[w][t];
            }
        }
        self.hard_edges += o.hard_edges;
        self.points += o.points;
        self.split_corners += o.split_corners;
        self.seconds += o.seconds;
    }
}

/// The file's normal of each corner, polygon by polygon.
fn file_normals(mesh: &Mesh) -> Vec<Vec<Option<glam::DVec3>>> {
    mesh.attributes.corner_normals[IMPORTED_NORMAL_MAP]
        .iter()
        .map(|row| row.to_options())
        .collect()
}

/// Corners of `rebuilt` within each tolerance of the file's.
fn count_matches(file: &[Vec<Option<glam::DVec3>>], rebuilt: &[Vec<glam::DVec3>]) -> [usize; 2] {
    let mut out = [0; 2];
    for (frow, rrow) in file.iter().zip(rebuilt) {
        for (f, r) in frow.iter().zip(rrow) {
            let Some(f) = f else { continue };
            let angle = f.normalize_or_zero().angle_between(r.normalize_or_zero());
            for (t, deg) in TOLERANCES_DEG.iter().enumerate() {
                if angle.to_degrees() <= *deg {
                    out[t] += 1;
                }
            }
        }
    }
    out
}

/// The VN-1 rebuild options for hard-edge way `w` (1..).
fn options(w: usize) -> NormalOptions {
    let plain = |area: bool, angle: bool| NormalOptions {
        area_weighting: area,
        angle_weighting: angle,
        sum_coplanar_areas: false,
        full_weighting: true,
        harden_smoothing_groups: false,
        ..NormalOptions::default()
    };
    match w {
        1 => NormalOptions {
            harden_smoothing_groups: false,
            ..NormalOptions::default()
        },
        2 => plain(false, false),
        3 => plain(true, false),
        4 => plain(false, true),
        _ => plain(true, true),
    }
}

/// The rebuilt map's normals, polygon by polygon.
fn map_rows(mesh: &Mesh) -> Vec<Vec<glam::DVec3>> {
    let name = vertex_normals::shown_map_name(mesh).unwrap_or_default();
    mesh.attributes.corner_normals[name]
        .iter()
        .map(|row| {
            row.to_options()
                .into_iter()
                .map(Option::unwrap_or_default)
                .collect()
        })
        .collect()
}

/// Corners whose point carries more than one of the file's normals.
fn split_corners(mesh: &Mesh, file: &[Vec<Option<glam::DVec3>>]) -> usize {
    let mut first: Vec<Option<glam::DVec3>> = vec![None; mesh.vertices.len()];
    let mut split = vec![false; mesh.vertices.len()];
    for (face, row) in mesh.faces.iter().zip(file) {
        for (&v, n) in face.vertices.iter().zip(row) {
            let Some(n) = n.map(|n| n.normalize_or_zero()) else {
                continue;
            };
            match first[v as usize] {
                None => first[v as usize] = Some(n),
                Some(m) if m.angle_between(n).to_degrees() > TOLERANCES_DEG[0] => {
                    split[v as usize] = true
                }
                _ => {}
            }
        }
    }
    mesh.faces
        .iter()
        .flat_map(|f| &f.vertices)
        .filter(|&&v| split[v as usize])
        .count()
}

/// One mesh's findings.
fn probe_mesh(mesh: &Mesh, smoothing: &SmoothingSettings) -> Result<Found> {
    let start = Instant::now();
    let file = file_normals(mesh);
    let mut found = Found {
        meshes: 1,
        polygons: mesh.faces.len(),
        points: mesh.vertices.len(),
        ..Default::default()
    };
    for row in &file {
        found.corners += row.len();
        found.corners_without += row.iter().filter(|n| n.is_none()).count();
    }
    let with = found.corners - found.corners_without;
    let mut record = |w: usize, m: [usize; 2]| {
        found.corners_match[w] = m;
        for (t, &matching) in m.iter().enumerate() {
            if matching == with && found.corners_without == 0 {
                found.meshes_match[w][t] = 1;
                found.polygons_match[w][t] = mesh.faces.len();
            }
        }
    };
    let mut plain = mesh.clone();
    plain.attributes.corner_normals.clear();
    plain.attributes.normal_map_order.clear();
    record(
        0,
        count_matches(&file, &mesh_corner_normals(&plain, smoothing)),
    );
    let hard = vertex_normals::convert_to_hard_edges(mesh, smoothing, false)?;
    let mut hard_plain = hard.clone();
    hard_plain.attributes.corner_normals.clear();
    hard_plain.attributes.normal_map_order.clear();
    let mut hard_count = 0;
    for w in 1..WAYS.len() {
        let rebuilt = vertex_normals::recalculate(&hard_plain, &options(w))?;
        record(w, count_matches(&file, &map_rows(&rebuilt)));
        hard_count = vertex_normals::hard_edges(&rebuilt).len();
    }
    found.hard_edges = hard_count;
    found.split_corners = split_corners(mesh, &file);
    found.seconds = start.elapsed().as_secs_f64();
    Ok(found)
}

fn gb(bytes: usize) -> f64 {
    bytes as f64 / 1e9
}

fn report(all: &Found, polygons_total: usize, imported_s: f64) {
    let row = std::mem::size_of::<NormalRow>();
    println!(
        "PROBE import {imported_s:.1} s; meshes with file normals {}",
        all.meshes
    );
    println!(
        "PROBE polygons {} of {polygons_total} in those meshes; corners {} ({} without a normal); points {}",
        all.polygons, all.corners, all.corners_without, all.points
    );
    println!(
        "PROBE map now ~{:.2} GB ({row} B a polygon); hard edges found {}",
        gb(all.polygons * row),
        all.hard_edges
    );
    for (w, way) in WAYS.iter().enumerate() {
        for (t, deg) in TOLERANCES_DEG.iter().enumerate() {
            println!(
                "PROBE {way} @{deg}°: corners {:.1}%, whole meshes {} of {}, frees ~{:.2} GB",
                100. * all.corners_match[w][t] as f64 / all.corners.max(1) as f64,
                all.meshes_match[w][t],
                all.meshes,
                gb(all.polygons_match[w][t] * row)
            );
        }
    }
    let per_point = all.points * 12 + all.split_corners * 16;
    println!(
        "PROBE per point: {:.1}% of corners at split points; a normal per point + split corners ~{:.2} GB",
        100. * all.split_corners as f64 / all.corners.max(1) as f64,
        gb(per_point)
    );
    println!("PROBE mesh work {:.1} s (summed over threads)", all.seconds);
}

#[test]
#[ignore = "probe: OPERANDI_PROBE_OBJ=<file.obj>, see the file's header"]
fn normal_bake_probe() {
    let Some(path) = std::env::var_os("OPERANDI_PROBE_OBJ") else {
        println!("PROBE set OPERANDI_PROBE_OBJ");
        return;
    };
    let start = Instant::now();
    let scene = interchange::import(std::path::Path::new(&path))
        .expect("the file imports")
        .scene;
    let imported_s = start.elapsed().as_secs_f64();
    let polygons_total = scene.items.iter().map(|i| i.mesh.faces.len()).sum();
    let meshes: Vec<&Mesh> = scene
        .items
        .iter()
        .map(|i| &*i.mesh)
        .filter(|m| {
            m.attributes
                .corner_normals
                .contains_key(IMPORTED_NORMAL_MAP)
        })
        .collect();
    let found: Vec<Found> = meshes
        .par_iter()
        .map(|m| probe_mesh(m, &scene.smoothing).expect("probe a mesh"))
        .collect();
    let mut all = Found::default();
    for f in &found {
        all.add(f);
    }
    report(&all, polygons_total, imported_s);
}

/// The probe itself on a small file: a cube whose file normals are flat
/// per side qualifies as hard edges (every edge hard).
#[test]
fn normal_bake_probe_finds_a_flat_cube() {
    let dir = std::env::temp_dir().join(format!("operandi-bake-probe-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("cube.obj");
    let text = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv 0 0 1\nv 1 0 1\nv 1 1 1\nv 0 1 1\n\
        vn 0 0 -1\nvn 0 0 1\nvn 0 -1 0\nvn 1 0 0\nvn 0 1 0\nvn -1 0 0\n\
        f 1//1 4//1 3//1 2//1\nf 5//2 6//2 7//2 8//2\nf 1//3 2//3 6//3 5//3\n\
        f 2//4 3//4 7//4 6//4\nf 3//5 4//5 8//5 7//5\nf 4//6 1//6 5//6 8//6\n";
    std::fs::write(&path, text).unwrap();
    let scene = interchange::import(&path).unwrap().scene;
    let mesh = scene
        .items
        .iter()
        .find(|i| !i.mesh.faces.is_empty())
        .unwrap();
    let found = probe_mesh(&mesh.mesh, &scene.smoothing).unwrap();
    assert_eq!(found.corners, 24);
    assert_eq!(found.hard_edges, 12);
    // Hard edges rebuild every flat side with any weighting.
    for (way, matched) in WAYS.iter().zip(&found.meshes_match).skip(1) {
        assert_eq!(*matched, [1, 1], "{way}");
    }
    assert_eq!(
        found.split_corners, 24,
        "every corner of a flat cube splits"
    );
}
