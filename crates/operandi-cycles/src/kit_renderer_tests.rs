//! A kit renderer end to end: the example kit (examples/kits/
//! snapshot_preview) packed, installed and turned on, rendering a cube
//! from its snapshot. Builds the kit's helper with cargo, so it's opt-in:
//! `cargo test --locked --workspace -- kit_renderer_tests --ignored`.
use super::*;
use operandi_core::kit_folder::{self, KitState};
use operandi_core::kit_render;
use operandi_core::{Command, Editor, Mesh};

#[cfg(unix)]
#[test]
#[ignore = "builds the example kit's helper; run by hand (see the comment)"]
fn the_example_kit_renders_a_cube() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = std::env::temp_dir().join(format!("oc-kit-render-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    let packed = std::process::Command::new(repo.join("scripts/package-kit.sh"))
        .arg(repo.join("examples/kits/snapshot_preview"))
        .arg(&out)
        .status()
        .unwrap();
    assert!(packed.success());
    let pack = std::fs::read_dir(&out)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|e| e == "opkit"))
        .expect("a packed kit");
    let kits = out.join("Kits");
    assert_eq!(
        kit_folder::install(&pack, &kits, false).unwrap(),
        "snapshot_preview"
    );
    let mut state = KitState::default();
    state.enabled.insert("snapshot_preview".into());
    let report = kit_render::load(&kit_folder::discover(&kits), &state, &out.join("caches"));
    assert!(report.problems.is_empty(), "{:?}", report.problems);
    let renderer = report.renderers[0].clone();
    assert_eq!(renderer.id, "snapshot_preview.preview");

    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    let view = View::perspective(DVec3::new(0., 0., 6.), DVec3::X, DVec3::Y, -DVec3::Z, 0.4);
    let meshes = scene_meshes(&e.scene).unwrap();
    let settings = final_settings(&e.scene, 40, 30, view, &[]);
    let names = vec!["combined".to_owned(), "depth".to_owned()];
    let prepared = snapshot::prepare(&e.scene, &meshes, &settings, &names);
    let control = RenderControl::default();
    let image =
        kit_renderer::render(&renderer, prepared, &meshes, &settings, None, &control).unwrap();
    assert_eq!((image.width, image.height), (40, 30));
    let px = |x: usize, y: usize| &image.rgba[(y * 40 + x) * 4..(y * 40 + x) * 4 + 4];
    // The cube covers the centre; the corner is background.
    assert_eq!(px(20, 15)[3], 1.0);
    assert_eq!(px(0, 0)[3], 0.0);
    assert!(px(20, 15)[0] > 0.0);
    let depth = &image
        .passes
        .iter()
        .find(|(p, _)| *p == Pass::Depth)
        .unwrap()
        .1;
    let d = depth[(15 * 40 + 20) * 4];
    assert!(
        (d - 5.5).abs() < 0.01,
        "the 1 m cube's front is 5.5 m away: {d}"
    );
    assert!(control.notes().iter().any(|n| n.contains("triangles")));
    // Its own settings reach the helper: Normals shows the front face's
    // normal (+Z) as a colour.
    kit_render::set_kit_renderers(report.renderers.clone());
    e.scene.render.renderer = renderer.id.clone();
    let mode = renderer.setting("mode").unwrap();
    let normals = mode.parse("Normals").unwrap();
    kit_render::set_setting_value(&mut e.scene.render, &renderer.id, mode, &normals).unwrap();
    let prepared = snapshot::prepare(&e.scene, &meshes, &settings, &names);
    let image =
        kit_renderer::render(&renderer, prepared, &meshes, &settings, None, &control).unwrap();
    kit_render::set_kit_renderers(Vec::new());
    let at = (15 * 40 + 20) * 4;
    assert_eq!(&image.rgba[at..at + 4], [0.5, 0.5, 1.0, 1.0]);
    let _ = std::fs::remove_dir_all(&out);
}
