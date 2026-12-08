//! Export conformance (issue #226): a representative set of exports must
//! pass OpenUSD's validators, carry model kinds and extents, match the
//! copies committed in `fixtures/usd/conformance` (which cloud CI checks
//! again with `usdchecker`), and survive export -> import -> export.
//!
//! Regenerate the committed copies after a deliberate export change with
//! `OPERANDI_USD_CONFORMANCE_UPDATE=1 cargo test -p operandi-usd --features usd conformance`.
use crate::conformance::{Finding, validate};
use crate::plan_tests::{add_box, box_scene};
use glam::DVec3;
use operandi_core::Scene;
use operandi_core::camera_light::{CameraSettings, LightKind, LightSettings};
use operandi_core::interchange::ExportFormat;
use operandi_core::scene::Transform;
use std::path::{Path, PathBuf};

/// A new empty folder (unique, as tests run side by side).
fn scratch(name: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir()
        .join("operandi-usd-conformance")
        .join(format!("{name}-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The committed sample exports.
fn fixtures() -> PathBuf {
    repo().join("fixtures/usd/conformance")
}

fn placed(x: f64, y: f64, z: f64) -> Transform {
    Transform {
        translation: DVec3::new(x, y, z),
        ..Default::default()
    }
}

/// A box with two UV sets, material tags (subsets bound to materials),
/// parts and selection sets, maps and a morph.
fn mesh_sample() -> Scene {
    let mut scene = crate::export_gaps_tests::feature_scene();
    scene.materials.insert(
        "Red".into(),
        operandi_core::Material {
            color: [0.8, 0.1, 0.1],
            ..Default::default()
        },
    );
    let mesh = scene.items[0].mesh.shared_mut();
    for (name, scale) in [("Texture", 1.0), ("Detail", 4.0)] {
        let uvs = mesh
            .faces
            .iter()
            .map(|f| {
                (0..f.vertices.len())
                    .map(|c| {
                        let a = c as f64 * std::f64::consts::FRAC_PI_2;
                        Some(glam::DVec2::new(a.cos(), a.sin()) * 0.5 * scale + 0.5)
                    })
                    .collect()
            })
            .collect();
        mesh.uv_maps.insert(name.into(), uvs);
    }
    mesh.faces[2].material = "Red".into();
    mesh.faces[3].material = "Red".into();
    scene
}

/// Two Mesh Instances of one box, and a 20-copy scatter of another,
/// which is written as a PointInstancer.
fn instances_sample() -> Scene {
    let mut scene = crate::point_instancer_tests::scatter(20);
    let source = add_box(&mut scene, "Crate", None);
    let shared = scene.item(source).unwrap().mesh.clone();
    for (name, x) in [("Crate_A", 3.0), ("Crate_B", -3.0)] {
        let id = add_box(&mut scene, name, None);
        let item = scene.item_mut(id).unwrap();
        item.instance_of = Some(source);
        item.mesh = shared.clone();
        item.transform.translation.x = x;
    }
    scene
}

/// A box, a camera and every light: directional, point, spot, area,
/// portal, cylinder, photometric (with its IES file), mesh and the
/// environment's dome.
fn lights_sample(dir: &Path) -> Scene {
    let mut scene = box_scene("Stage");
    let camera = scene
        .add_camera(CameraSettings::default(), placed(0.0, 1.0, 5.0))
        .unwrap();
    scene.item_mut(camera).unwrap().name = "Camera".into();
    let ies = dir.join("downlight.ies");
    std::fs::copy(
        repo().join("fixtures/photometry/operandi-downlight.ies"),
        &ies,
    )
    .unwrap();
    for (i, kind) in [
        LightKind::Directional,
        LightKind::Point,
        LightKind::Spot,
        LightKind::Area,
        LightKind::Portal,
        LightKind::Cylinder,
        LightKind::Photometric,
    ]
    .into_iter()
    .enumerate()
    {
        let mut light = LightSettings::new(kind);
        if kind == LightKind::Photometric {
            light.photometry_file = ies.display().to_string();
        }
        let id = scene
            .add_light(light, placed(i as f64 - 3.0, 3.0, 0.0))
            .unwrap();
        scene.item_mut(id).unwrap().name = format!("{kind:?}");
    }
    let panel = crate::mesh_lights_tests::panel(&mut scene, "Glow panel");
    crate::mesh_lights_tests::mesh_light(&mut scene, panel, "Mesh", true);
    scene.add_environment().unwrap();
    scene
}

/// The Blender-made USD-T1 scene read in (fixtures/usd/usd_t1): its
/// materials go out as MaterialX networks (OpenPBR with image textures)
/// beside their Preview Surfaces.
fn materialx_sample() -> Scene {
    let path = repo().join("fixtures/usd/usd_t1/usd_t1.usdc");
    crate::import(&path, &Default::default()).unwrap().scene
}

/// A Preview Surface with an image map.
fn materials_sample() -> Scene {
    let mut scene = box_scene("Painted");
    let picture = repo().join("fixtures/usd/usd_t1/base_color.png");
    crate::plan_tests::add_image_layer(&mut scene, &picture.to_string_lossy());
    let plain = add_box(&mut scene, "Plain", None);
    scene.item_mut(plain).unwrap().transform.translation.x = 2.0;
    scene
}

/// The bouncing ball (TL-80..84): moved and squashed over 24 frames.
fn animation_sample() -> Scene {
    let (e, _) = crate::anim_usd_tests::ball();
    e.evaluated(operandi_core::evaluate::Purpose::Final)
        .into_owned()
}

/// An arm bound to a skeleton, its elbow bending over 24 frames: a
/// SkelRoot whose extent changes over time.
fn skinned_sample() -> Scene {
    let (e, _) = crate::skel_usd_tests::arm(false);
    e.evaluated(operandi_core::evaluate::Purpose::Final)
        .into_owned()
}

/// Every kind of curve, beside one quad.
fn curves_sample() -> Scene {
    crate::curves_tests::curves_scene()
}

/// Groups inside groups, an item inside a mesh item, hidden items and a
/// hidden group, and a camera inside a group.
fn hierarchy_sample() -> Scene {
    let mut scene = Scene::default();
    scene.items.clear();
    let set = scene.add_group_locator_named(Some("Set".into())).unwrap();
    let table = add_box(&mut scene, "Table", Some(set));
    let cup = add_box(&mut scene, "Cup", Some(table));
    scene.item_mut(cup).unwrap().transform.translation.y = 1.0;
    let hidden = add_box(&mut scene, "Hidden box", Some(set));
    scene.item_mut(hidden).unwrap().visible = false;
    let shelf = scene.add_group_locator_named(Some("Shelf".into())).unwrap();
    scene.item_mut(shelf).unwrap().parent = Some(set);
    let book = add_box(&mut scene, "Book", Some(shelf));
    scene.item_mut(book).unwrap().transform.translation.x = 2.0;
    let off = scene
        .add_group_locator_named(Some("Hidden group".into()))
        .unwrap();
    scene.item_mut(off).unwrap().visible = false;
    add_box(&mut scene, "Inside hidden", Some(off));
    let rig = scene
        .add_group_locator_named(Some("Cameras".into()))
        .unwrap();
    let camera = scene
        .add_camera(CameraSettings::default(), placed(0.0, 1.0, 5.0))
        .unwrap();
    let item = scene.item_mut(camera).unwrap();
    item.name = "Shot".into();
    item.parent = Some(rig);
    scene
}

/// The samples by name; `dir` holds anything they read (the IES file).
fn samples(dir: &Path) -> Vec<(&'static str, Scene)> {
    vec![
        ("animation", animation_sample()),
        ("curves", curves_sample()),
        ("hierarchy", hierarchy_sample()),
        ("instances", instances_sample()),
        ("lights", lights_sample(dir)),
        ("materials", materials_sample()),
        ("materialx", materialx_sample()),
        ("mesh", mesh_sample()),
        ("skinned", skinned_sample()),
    ]
}

/// Exports every sample as .usda into `out` and returns their paths.
fn export_samples(out: &Path) -> Vec<(&'static str, PathBuf)> {
    let inputs = scratch("inputs");
    samples(&inputs)
        .into_iter()
        .map(|(name, scene)| {
            let path = out.join(format!("{name}.usda"));
            crate::export(&path, &scene, ExportFormat::Usda)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            (name, path)
        })
        .collect()
}

fn errors_and_warnings(path: &Path) -> (Vec<Finding>, Vec<Finding>) {
    let found = validate(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    found.into_iter().partition(Finding::is_error)
}

/// Every sample passes OpenUSD's validators with no errors (warnings are
/// printed), as .usda, .usdc and .usdz.
#[test]
fn every_sample_passes_openusd_validation() {
    let dir = scratch("validate");
    let mut failures = Vec::new();
    let mut paths: Vec<PathBuf> = export_samples(&dir).into_iter().map(|(_, p)| p).collect();
    let inputs = scratch("inputs-binary");
    for (name, scene) in samples(&inputs) {
        for ext in ["usdc", "usdz"] {
            let path = dir.join(format!("{name}-binary.{ext}"));
            let format = if ext == "usdz" {
                ExportFormat::Usdz
            } else {
                ExportFormat::Usdc
            };
            crate::export(&path, &scene, format).unwrap_or_else(|e| panic!("{name}: {e}"));
            paths.push(path);
        }
    }
    for path in &paths {
        let (errors, warnings) = errors_and_warnings(path);
        let name = path.file_name().unwrap().to_string_lossy();
        for w in &warnings {
            eprintln!("{name}: {w}");
        }
        failures.extend(errors.iter().map(|e| format!("{name}: {e}")));
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The validator itself catches a broken file, so a pass means something.
#[test]
fn the_validator_reports_errors() {
    let dir = scratch("broken");
    let path = dir.join("broken.usda");
    // A material binding to nothing, a subset outside its mesh's faces and
    // no stage metadata.
    std::fs::write(
        &path,
        r#"#usda 1.0
def Mesh "M" (prepend apiSchemas = ["MaterialBindingAPI"])
{
    int[] faceVertexCounts = [3]
    int[] faceVertexIndices = [0, 1, 2]
    point3f[] points = [(0, 0, 0), (1, 0, 0), (0, 1, 0)]
    def GeomSubset "S"
    {
        uniform token elementType = "face"
        uniform token familyName = "materialBind"
        int[] indices = [7]
    }
}
"#,
    )
    .unwrap();
    let (errors, _) = errors_and_warnings(&path);
    let names: Vec<&str> = errors.iter().map(|e| e.validator.as_str()).collect();
    for want in [
        "usdGeomValidators:SubsetFamilies",
        "usdGeomValidators:StageMetadataChecker",
        "operandi:ExtentChecker",
    ] {
        assert!(names.contains(&want), "{want} missing from {names:?}");
    }
}

/// Every file under `dir`, by path relative to it, with its bytes.
fn files_under(dir: &Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut std::collections::BTreeMap<String, Vec<u8>>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(rel, std::fs::read(&path).unwrap());
            }
        }
    }
    let mut out = Default::default();
    walk(dir, dir, &mut out);
    out
}

/// The committed samples in fixtures/usd/conformance (which cloud CI runs
/// `scripts/usd-conformance-check.py` over) are what the export writes
/// today. After a deliberate export change, rewrite them with
/// `OPERANDI_USD_CONFORMANCE_UPDATE=1`.
#[test]
fn committed_samples_are_up_to_date() {
    let dir = scratch("fixtures");
    export_samples(&dir);
    let fresh = files_under(&dir);
    let fixtures = fixtures();
    if std::env::var_os("OPERANDI_USD_CONFORMANCE_UPDATE").is_some() {
        for old in files_under(&fixtures).keys() {
            if old != "README.md" {
                std::fs::remove_file(fixtures.join(old)).unwrap();
            }
        }
        for (rel, bytes) in &fresh {
            let to = fixtures.join(rel);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::write(to, bytes).unwrap();
        }
        // Drop texture folders left empty.
        for entry in std::fs::read_dir(&fixtures).unwrap().flatten() {
            if entry.path().is_dir() {
                let _ = std::fs::remove_dir(entry.path());
            }
        }
        return;
    }
    let mut committed = files_under(&fixtures);
    committed.remove("README.md");
    let stale: Vec<&String> = fresh
        .keys()
        .chain(committed.keys())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .filter(|rel| fresh.get(*rel) != committed.get(*rel))
        .collect();
    assert!(
        stale.is_empty(),
        "fixtures/usd/conformance is out of date ({stale:?}); after a deliberate export \
         change rewrite it with OPERANDI_USD_CONFORMANCE_UPDATE=1 cargo test -p operandi-usd \
         --features usd committed_samples"
    );
}

/// `line` split into its numbers and the text between them.
fn numbers_and_rest(line: &str) -> (Vec<f64>, String) {
    let mut numbers = Vec::new();
    let mut rest = String::new();
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let starts_number = chars[i].is_ascii_digit()
            || (chars[i] == '-' && chars.get(i + 1).is_some_and(char::is_ascii_digit));
        // Digits inside a name ("Rock_12", "rotateXYZ") stay text.
        let in_word = i > 0 && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_');
        if starts_number && !in_word {
            let start = i;
            i += 1;
            while i < chars.len()
                && (chars[i].is_ascii_digit()
                    || chars[i] == '.'
                    || chars[i] == 'e'
                    || ((chars[i] == '-' || chars[i] == '+') && chars[i - 1] == 'e'))
            {
                i += 1;
            }
            let text: String = chars[start..i].iter().collect();
            match text.parse() {
                Ok(n) => {
                    numbers.push(n);
                    rest.push('#');
                }
                Err(_) => rest.push_str(&text),
            }
        } else {
            rest.push(chars[i]);
            i += 1;
        }
    }
    (numbers, rest)
}

/// The first line where `a` and `b` differ by more than float rounding
/// (relative 1e-5, and -0 is 0), with both lines.
fn first_difference(a: &str, b: &str) -> Option<(usize, String, String)> {
    let (la, lb): (Vec<&str>, Vec<&str>) = (a.lines().collect(), b.lines().collect());
    for i in 0..la.len().max(lb.len()) {
        let (x, y) = (
            la.get(i).copied().unwrap_or(""),
            lb.get(i).copied().unwrap_or(""),
        );
        let ((nx, rx), (ny, ry)) = (numbers_and_rest(x), numbers_and_rest(y));
        let close = nx.len() == ny.len()
            && nx
                .iter()
                .zip(&ny)
                .all(|(p, q)| (p - q).abs() <= 1e-5 * p.abs().max(q.abs()).max(1.0));
        if rx != ry || !close {
            return Some((i + 1, x.to_string(), y.to_string()));
        }
    }
    None
}

/// `text` without its MaterialX networks: the materialxGraph flags, the
/// `outputs:mtlx:surface` connections and the `ND_` shader prims.
fn without_materialx(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        if line.contains("materialxGraph = 1") || line.contains("outputs:mtlx:surface") {
            i += 1;
            continue;
        }
        if line.trim_start().starts_with("def Shader ") {
            // The prim runs to the closing brace at its own indentation.
            let indent = &line[..line.len() - line.trim_start().len()];
            let close = format!("{indent}}}");
            let end = (i..lines.len()).find(|&j| lines[j] == close).unwrap_or(i);
            if lines[i..=end].iter().any(|l| l.contains("info:id = \"ND_")) {
                if out.last().is_some_and(|l| l.trim().is_empty()) {
                    out.pop();
                }
                i = end + 1;
                continue;
            }
        }
        out.push(line);
        i += 1;
    }
    out.join("\n")
}

/// Export -> import -> export writes the same USD, give or take float
/// rounding, with one documented difference (docs/USD_CONFORMANCE.md):
/// a material that went out as a Preview Surface only comes back as a
/// MaterialX graph material, so the second export adds its MaterialX
/// network. A third pass then changes nothing at all.
#[test]
fn export_import_export_writes_the_same_usd() {
    let passes: Vec<PathBuf> = (0..3).map(|n| scratch(&format!("pass{n}"))).collect();
    let mut failures = Vec::new();
    for (name, first) in export_samples(&passes[0]) {
        let mut texts = vec![std::fs::read_to_string(&first).unwrap()];
        let mut from = first;
        for dir in &passes[1..] {
            let back =
                crate::import(&from, &Default::default()).unwrap_or_else(|e| panic!("{name}: {e}"));
            let again = dir.join(format!("{name}.usda"));
            crate::export(&again, &back.scene, ExportFormat::Usda)
                .unwrap_or_else(|e| panic!("{name}: {e}"));
            texts.push(std::fs::read_to_string(&again).unwrap());
            from = again;
        }
        if let Some((line, a, b)) =
            first_difference(&without_materialx(&texts[0]), &without_materialx(&texts[1]))
        {
            failures.push(format!(
                "{name}, first round trip, line {line}:\n  {a}\n  {b}"
            ));
        }
        if let Some((line, a, b)) = first_difference(&texts[1], &texts[2]) {
            failures.push(format!(
                "{name}, second round trip, line {line}:\n  {a}\n  {b}"
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// Each `def` prim's name and its kind ("" for none), in file order.
fn kinds(text: &str) -> Vec<(String, String)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let t = line.trim_start();
        if !(t.starts_with("def ") || t.starts_with("class ")) {
            continue;
        }
        let name = t.split('"').nth(1).unwrap_or_default().to_string();
        // The prim's metadata runs from its "(" to the line before "{".
        let kind = lines[i + 1..]
            .iter()
            .take_while(|l| l.trim() != "{")
            .find_map(|l| l.trim().strip_prefix("kind = \""))
            .map(|k| k.trim_end_matches('"').to_string())
            .unwrap_or_default();
        out.push((name, kind));
    }
    out
}

/// The model hierarchy (crate::kind): /root an assembly, grouping items
/// groups, items with geometry components, and nothing with a kind below
/// a component or under an item without geometry.
#[test]
fn exports_carry_a_valid_model_hierarchy() {
    let dir = scratch("kinds");
    let paths = export_samples(&dir);
    let text = |name: &str| {
        let (_, p) = paths.iter().find(|(n, _)| *n == name).unwrap();
        std::fs::read_to_string(p).unwrap()
    };
    let hierarchy = kinds(&text("hierarchy"));
    let kind_of = |name: &str| {
        hierarchy
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, k)| k.as_str())
            .unwrap_or_else(|| panic!("no prim {name}"))
    };
    for (name, kind) in [
        ("root", "assembly"),
        ("_materials", ""),
        ("Set", "group"),
        ("Table", "component"),
        // Below a component: no model kind.
        ("Cup", ""),
        ("Hidden_box", "component"),
        ("Shelf", "group"),
        ("Book", "component"),
        ("Hidden_group", "group"),
        ("Inside_hidden", "component"),
        // No geometry at or below: no kind.
        ("Cameras", ""),
        ("Shot", ""),
    ] {
        assert_eq!(kind_of(name), kind, "{name}");
    }
    let instances = kinds(&text("instances"));
    let named = |name: &str| -> Vec<&str> {
        instances
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, k)| k.as_str())
            .collect()
    };
    // The prototypes have no kind (they sit in a class under /root); the
    // item holding the PointInstancer and each Mesh Instance item are
    // components, their instance holders not.
    assert_eq!(named("Rock"), ["", "", "component", "", ""]);
    assert_eq!(named("Field"), ["component"]);
    assert_eq!(named("Crate_A"), ["component", ""]);
    // OpenUSD agrees: every model prim is reachable through models.
    for (name, path) in &paths {
        let found = validate(path).unwrap();
        assert!(
            found.iter().all(|f| !f.message.contains("kind")),
            "{name}: {found:?}"
        );
    }
}

/// Boundable prims the writers used to leave without an extent now have
/// one, and the skinned arm's SkelRoot extent follows the bend over time
/// (the validator's operandi:ExtentChecker checks the values).
#[test]
fn extents_cover_instancers_lights_and_animation() {
    let dir = scratch("extents");
    let paths = export_samples(&dir);
    let text = |name: &str| {
        let (_, p) = paths.iter().find(|(n, _)| *n == name).unwrap();
        std::fs::read_to_string(p).unwrap()
    };
    let after = |text: &str, prim: &str| -> String {
        let at = text.find(prim).unwrap_or_else(|| panic!("no {prim}"));
        text[at..].lines().take(30).collect::<Vec<_>>().join("\n")
    };
    let instances = text("instances");
    assert!(after(&instances, "def PointInstancer").contains("float3[] extent = "));
    let lights = text("lights");
    for light in [
        "def SphereLight",
        "def RectLight",
        "def CylinderLight",
        "def PortalLight",
    ] {
        assert!(
            after(&lights, light).contains("float3[] extent = "),
            "{light}"
        );
    }
    let skinned = text("skinned");
    assert!(
        after(&skinned, "def SkelRoot \"root\"").contains("float3[] extent.timeSamples = {"),
        "{skinned}"
    );
    let curves = text("curves");
    // Curves extents include half their widths.
    assert!(
        curves
            .contains("float3[] extent = [(-1.5263565, 0.735, -1.265), (1.265, 5.165, 1.2812628)]")
    );
}
