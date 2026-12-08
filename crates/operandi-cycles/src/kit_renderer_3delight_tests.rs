//! 3Delight through the Hydra kit: with the 3Delight kit installed and
//! on, the Hydra kit offers 3Delight, and a snapshot of a red, lit cube
//! renders with it. 3Delight is closed source and each user installs it
//! (a free download); the 3Delight kit (its own repository,
//! operandi-kit-3delight) carries only HydraNSI, its Hydra plug-in, and
//! Operandi hands the Hydra helper the plug-in folder and 3Delight's
//! library (`kit_hydra`). These need the Hydra kit built
//! (`scripts/build-hydra-helper.sh`), the 3Delight kit built (its
//! `scripts/build.sh`; found in `OPERANDI_3DELIGHT_KIT`, else in
//! `operandi-kit-3delight/kit/delight` next to this checkout) and
//! 3Delight installed (found where the kit looks, or in `DELIGHT`);
//! without them they say so and pass. 3Delight's MaterialX shaders need
//! the material to say its MaterialX version, or OpenPBR renders black
//! (the helper's `ors_stage.cpp` sets it).
use super::*;
use operandi_core::camera_light::{LightKind, LightSettings};
use operandi_core::kit_folder::{self, KitState};
use operandi_core::kit_render::{self, KitRenderer};
use operandi_core::kits::kit_hydra;
use operandi_core::shader_tree::NodeKind;
use operandi_core::{Command, Editor, Mesh, Transform};
use std::path::PathBuf;

/// The 3Delight kit's folder, when it is built.
fn delight_kit() -> Option<PathBuf> {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let kit = std::env::var_os("OPERANDI_3DELIGHT_KIT")
        .map(PathBuf::from)
        .or_else(|| {
            // Next to this checkout (~/Developer/operandi-kit-3delight).
            let parent = std::fs::canonicalize(&repo).ok()?.parent()?.to_path_buf();
            Some(parent.join("operandi-kit-3delight/kit/delight"))
        })?;
    kit.join("usd-plugins/hdNSI/resources/plugInfo.json")
        .is_file()
        .then_some(kit)
}

/// A Kits folder with the built Hydra kit and the 3Delight kit, when both
/// are built.
pub(super) fn kit_with_3delight() -> Option<PathBuf> {
    let hydra = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../development/hydra/kit/hydra");
    let helper = hydra.join(format!(
        "bin/{}/operandi-hydra{}",
        operandi_core::kit_manifest::this_platform(),
        std::env::consts::EXE_SUFFIX
    ));
    let (Some(delight), true) = (delight_kit(), helper.is_file()) else {
        eprintln!(
            "skipped: needs the Hydra kit (scripts/build-hydra-helper.sh) and the \
             3Delight kit (operandi-kit-3delight's scripts/build.sh, or OPERANDI_3DELIGHT_KIT)"
        );
        return None;
    };
    // Made once per test run: tests run in parallel, and one must not see
    // the folder before both kits are linked into it.
    static KITS: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    let kits = KITS
        .get_or_init(|| {
            let kits =
                std::env::temp_dir().join(format!("oc-3delight-kits-{}", std::process::id()));
            std::fs::create_dir_all(&kits).unwrap();
            link(&std::fs::canonicalize(hydra).unwrap(), &kits.join("hydra"));
            link(
                &std::fs::canonicalize(delight).unwrap(),
                &kits.join("delight"),
            );
            kits
        })
        .clone();
    if let Some(sdk) = std::env::var_os("DELIGHT") {
        kit_hydra::set_library_folders([("delight_folder".to_owned(), PathBuf::from(sdk))].into());
    }
    Some(kits)
}

#[cfg(unix)]
fn link(from: &std::path::Path, to: &std::path::Path) {
    let _ = std::os::unix::fs::symlink(from, to);
}
#[cfg(windows)]
fn link(from: &std::path::Path, to: &std::path::Path) {
    let _ = std::os::windows::fs::symlink_dir(from, to);
}

pub(super) fn delight(kits: &std::path::Path, caches: &std::path::Path) -> KitRenderer {
    let mut state = KitState::default();
    state.enabled.insert("hydra".into());
    state.enabled.insert("delight".into());
    let report = kit_render::load(&kit_folder::discover(kits), &state, caches);
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    report
        .renderers
        .into_iter()
        .find(|r| r.id == "hydra.nsi")
        .expect("the Hydra kit offers 3Delight once the 3Delight kit is on")
}

/// Turning the 3Delight kit off takes 3Delight out of the Hydra kit's list.
#[test]
fn turning_the_3delight_kit_off_removes_3delight() {
    let Some(kits) = kit_with_3delight() else {
        return;
    };
    let caches = temp("off");
    let mut state = KitState::default();
    state.enabled.insert("hydra".into());
    let report = kit_render::load(&kit_folder::discover(&kits), &state, &caches);
    let ids: Vec<&str> = report.renderers.iter().map(|r| r.id.as_str()).collect();
    assert!(ids.contains(&"hydra.storm"), "{ids:?}");
    assert!(!ids.contains(&"hydra.nsi"), "{ids:?}");
    let _ = std::fs::remove_dir_all(&caches);
}

pub(super) fn temp(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("oc-3delight-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 3Delight's free licence runs one render at a time ("E5050 Cannot run
/// more than one 3Delight free license at once"; the other picture comes
/// back empty), so the render tests take turns.
pub(super) fn one_render_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static RENDERS: std::sync::Mutex<()> = std::sync::Mutex::new(());
    RENDERS.lock().unwrap_or_else(|e| e.into_inner())
}

/// How much redder than green or blue the cube's centre must be.
const RED_OVER_OTHERS: f32 = 2.5;

/// The test picture's size: small, for a quick render.
const W: u32 = 64;
const H: u32 = 48;

/// A red 1 m cube on the origin, lit by one directional light.
fn red_lit_cube() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    e.scene
        .add_light(
            LightSettings::new(LightKind::Directional),
            Transform {
                rotation: DVec3::new(-50f64, 30., 0.).map(f64::to_radians),
                ..Default::default()
            },
        )
        .unwrap();
    for n in &mut e.scene.shader_tree.nodes {
        if let NodeKind::Material(m) = &mut n.kind {
            m.diffuse_color = [0.9, 0.1, 0.1];
        }
    }
    e
}

#[test]
fn the_hydra_kit_offers_3delight_with_its_settings() {
    let Some(kits) = kit_with_3delight() else {
        return;
    };
    let caches = temp("list");
    let renderer = delight(&kits, &caches);
    assert_eq!(renderer.label, "3Delight (Hydra)");
    let keys: Vec<&str> = renderer.settings.iter().map(|s| s.key.as_str()).collect();
    for wanted in ["nsi:global:shadingsamples", "nsi:global:pixelsamples"] {
        assert!(keys.contains(&wanted), "no {wanted} in {keys:?}");
    }
    assert!(
        renderer.outputs.iter().any(|o| o == "depth"),
        "{:?}",
        renderer.outputs
    );
    let _ = std::fs::remove_dir_all(&caches);
}

#[test]
fn the_hydra_kit_renders_a_red_lit_cube_with_3delight() {
    let Some(kits) = kit_with_3delight() else {
        return;
    };
    let _turn = one_render_at_a_time();
    let out = temp("render");
    let renderer = delight(&kits, &out.join("caches"));
    let e = red_lit_cube();
    let meshes = scene_meshes(&e.scene).unwrap();
    let view = View::perspective(DVec3::new(0., 0., 4.), DVec3::X, DVec3::Y, -DVec3::Z, 0.4);
    let settings = final_settings(&e.scene, W, H, view, &[]);
    let names = vec!["combined".to_owned()];
    let prepared = snapshot::prepare(&e.scene, &meshes, &settings, &names);
    let control = RenderControl::default();
    let image =
        kit_renderer::render(&renderer, prepared, &meshes, &settings, None, &control).unwrap();
    assert_eq!((image.width, image.height), (W, H));
    // Not blank: the cube covers the centre and is lit.
    let at = ((H / 2) * W + W / 2) as usize * 4;
    let centre = &image.rgba[at..at + 4];
    assert!(centre[3] > 0.99, "the cube covers the centre: {centre:?}");
    // The material's base colour comes through: red, not grey (OpenPBR's
    // white specular lifts green and blue a little: about 0.54 / 0.16).
    assert!(
        centre[0] > 0.05
            && centre[0] > RED_OVER_OTHERS * centre[1]
            && centre[0] > RED_OVER_OTHERS * centre[2],
        "the cube is red: {centre:?}"
    );
    let _ = std::fs::remove_dir_all(&out);
}

/// A textured material renders its colour map with 3Delight, not black.
/// Jason's toy biplane (imported USDZ maps) rendered solid black: textured
/// materials reached every delegate as UsdPreviewSurface only (a Storm
/// workaround), and 3Delight has no MaterialX shader for its primvar
/// reader (E6103), so the shader group failed. Other delegates now get
/// the OpenPBR MaterialX network, image reads included.
#[test]
fn a_textured_material_renders_its_colour_map_with_3delight() {
    let Some(kits) = kit_with_3delight() else {
        return;
    };
    let _turn = one_render_at_a_time();
    let out = temp("textured");
    let mut renderer = delight(&kits, &out.join("caches"));
    renderer
        .env
        .push(("OPERANDI_HYDRA_DUMP_USDA".into(), "1".into()));
    let mut e = red_lit_cube();
    // The maps paint the cube red over a grey base colour.
    for n in &mut e.scene.shader_tree.nodes {
        if let NodeKind::Material(m) = &mut n.kind {
            m.diffuse_color = [0.5, 0.5, 0.5];
        }
    }
    super::snapshot_tests::usdz_style_maps(&mut e, &out.join("maps"), [255, 0, 0]);
    let scene = e.evaluated(operandi_core::evaluate::Purpose::Final);
    let meshes = scene_meshes(&scene).unwrap();
    let view = View::perspective(DVec3::new(0., 0., 4.), DVec3::X, DVec3::Y, -DVec3::Z, 0.4);
    let settings = final_settings(&scene, W, H, view, &[]);
    let names = vec!["combined".to_owned()];
    let control = RenderControl::default();
    let prepared = snapshot::prepare(&scene, &meshes, &settings, &names);
    let image =
        kit_renderer::render(&renderer, prepared, &meshes, &settings, None, &control).unwrap();
    // The stage kept the MaterialX network for 3Delight (the helper copies
    // the dumped stage into the kit cache).
    let usda = std::fs::read_to_string(renderer.cache_dir.join("last-scene.usda")).unwrap();
    assert!(usda.contains("outputs:mtlx:surface"), "{usda}");
    let at = ((H / 2) * W + W / 2) as usize * 4;
    let centre = &image.rgba[at..at + 4];
    assert!(centre[3] > 0.99, "the cube covers the centre: {centre:?}");
    assert!(
        centre[0] > 0.05
            && centre[0] > RED_OVER_OTHERS * centre[1]
            && centre[0] > RED_OVER_OTHERS * centre[2],
        "the cube is the colour map's red, not black: {centre:?}"
    );
    let _ = std::fs::remove_dir_all(&out);
}
