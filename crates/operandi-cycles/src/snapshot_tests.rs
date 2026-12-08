//! Render snapshots (renderer kits slice A): what `snapshot` makes of a
//! scene, that it round-trips through its files, and that it carries the
//! Cycles hand-off's own meshes (the one-source check, KIT-2).
use super::*;
use operandi_core::camera_light::{LightKind, LightSettings};
use operandi_core::evaluate::Purpose;
use operandi_core::render_snapshot::{self as ors, Param};
use operandi_core::shader_tree::{NewLayer, NodeKind, ShaderTreeEdit, TextureSource};
use operandi_core::{Command, Editor, Mesh, Mode, Tool, Transform};

fn view() -> View {
    View::perspective(DVec3::new(0., 1., 8.), DVec3::X, DVec3::Y, -DVec3::Z, 0.4)
}

/// A box with five Replicator copies, a subdivided box, every light kind
/// and an image map on every surface.
pub(super) fn busy_scene(image: &std::path::Path) -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::splat(0.5), 0)
        .unwrap()
        .into();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.dispatch(Command::Activate(Tool::Array)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.duplicate.copier = Some(operandi_core::duplicate_copier::Copier::Replica);
    p.duplicate.array.count = [3, 1, 2];
    p.duplicate.placed = true;
    e.session.tweak_held = true;
    e.dispatch(Command::Preview(p)).unwrap();
    e.end_tweak();
    e.dispatch(Command::Drop).unwrap();
    // A subdivided box beside them.
    e.scene.new_mesh().unwrap();
    let cage = Mesh::box_mesh(DVec3::new(4., 0., 0.), DVec3::splat(0.5), 0).unwrap();
    let all: Vec<u32> = (0..cage.faces.len() as u32).collect();
    use operandi_core::subdivision::{Toggle, toggle};
    e.scene.active_mut().unwrap().mesh = toggle(&cage, &all, Toggle::CatmullClark).unwrap().into();
    for kind in LightKind::ALL {
        let mut light = LightSettings::new(kind);
        if kind == LightKind::Photometric {
            light.photometry_file = "/nonexistent/fixture.ies".into();
        }
        e.scene
            .add_light(
                light,
                Transform {
                    translation: DVec3::new(0., 3., 0.),
                    ..Default::default()
                },
            )
            .unwrap();
    }
    std::fs::write(image, b"not really a png").unwrap();
    let layer = e.scene.shader_tree.next_id;
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
        layer: NewLayer::ImageMap,
        selected: Some(4),
    }))
    .unwrap();
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::SetImage {
        node: layer,
        image: Some((image.to_string_lossy().into_owned(), 2, 2)),
    }))
    .unwrap();
    e
}

fn temp(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("oc-snapshot-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_busy_scene_round_trips_and_matches_the_cycles_hand_off() {
    let dir = temp("busy");
    let image = dir.join("grid.png");
    let e = busy_scene(&image);
    let scene = e.evaluated(Purpose::Final);
    let outputs = scene.shading_tree().render_outputs();
    let meshes = scene_meshes(&scene).unwrap();
    let settings = final_settings(&scene, 64, 48, view(), &outputs);
    let names = vec!["combined".to_owned(), "depth".to_owned()];
    let s = snapshot::snapshot(&scene, &meshes, &settings, &names);

    // One source (KIT-2): every hand-off mesh is a snapshot mesh or an
    // instance of one, with the same triangles.
    let copies: usize = s.instances.iter().map(|i| i.transforms.0.len()).sum();
    assert_eq!(s.meshes.len() + copies, meshes.len());
    let handed: usize = meshes.iter().map(|m| m.triangles.len()).sum();
    let sent: usize = s.meshes.iter().map(|m| m.triangles.0.len()).sum::<usize>()
        + s.instances
            .iter()
            .map(|i| i.transforms.0.len() * s.meshes[i.prototype].triangles.0.len())
            .sum::<usize>();
    assert_eq!(sent, handed);
    // The Replicator's five copies are instances of the original.
    assert_eq!(copies, 5);
    assert_eq!(s.instances[0].ids.len(), 5);
    // The subdivided box went at render level (more than its 12 triangles).
    let subdivided = s
        .meshes
        .iter()
        .find(|m| m.positions.0.iter().any(|p| p[0] > 3.0) || m.transform[3] > 3.0)
        .expect("the subdivided box");
    assert!(subdivided.triangles.0.len() > 12);
    for m in &s.meshes {
        assert_eq!(m.smooth.0.len(), m.triangles.0.len());
        if let Some(n) = &m.corner_normals {
            assert_eq!(n.0.len(), m.triangles.0.len() * 3);
        }
    }
    // Every light kind, in Operandi's units.
    let kinds: Vec<&str> = s.lights.iter().map(|l| l.kind.as_str()).collect();
    for k in [
        "distant",
        "point",
        "spot",
        "area",
        "cylinder",
        "photometric",
        "mesh",
        "dome",
        "portal",
    ] {
        assert!(kinds.contains(&k), "{k} in {kinds:?}");
    }
    let unit = |k: &str| {
        s.lights
            .iter()
            .find(|l| l.kind == k)
            .unwrap()
            .intensity_unit
            .clone()
    };
    assert_eq!(unit("distant"), "W/m2");
    assert_eq!(unit("spot"), "W/sr");
    assert_eq!(unit("area"), "W/sr/m2");
    let cylinder = s.lights.iter().find(|l| l.kind == "cylinder").unwrap();
    assert!(
        cylinder.mesh.is_some(),
        "a cylinder light names its glowing mesh"
    );
    // The image map is read by file path, listed once with its fingerprint.
    let path = std::path::absolute(&image)
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert_eq!(s.images.len(), 1);
    assert_eq!(s.images[0].path, path);
    assert_ne!(s.images[0].fingerprint, "missing");
    let textured = s
        .materials
        .iter()
        .find(|m| {
            m.openpbr
                .values()
                .any(|p| matches!(p, Param::Image(r) if r.image == path))
        })
        .expect("an image-read parameter");
    assert!(
        textured
            .materialx_text
            .as_deref()
            .is_some_and(|t| t.contains("materialx"))
    );
    assert_eq!(s.render.outputs, ["combined", "depth"]);
    assert_eq!((s.render.width, s.render.height), (64, 48));
    assert_eq!(s.camera.projection, "perspective");
    let fov = s.camera.fov_degrees.unwrap();
    assert!((fov - (2.0 * 0.4f64.atan()).to_degrees()).abs() < 1e-9);

    // Through the files and back, unchanged.
    let folder = dir.join("snapshot");
    ors::write(&s, &folder).unwrap();
    assert!(folder.join("materials").read_dir().unwrap().count() >= 1);
    assert_eq!(ors::read(&folder).unwrap(), s);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_procedural_is_flagged_approximate_with_its_nearest_value() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    let layer = e.scene.shader_tree.next_id;
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
        layer: NewLayer::Procedural(operandi_core::procedural::ProceduralKind::Checker),
        selected: Some(4),
    }))
    .unwrap();
    assert!(matches!(
        &e.scene.shader_tree.get(layer).unwrap().kind,
        NodeKind::Texture(t) if matches!(t.source, TextureSource::Procedural(_))
    ));
    let scene = e.evaluated(Purpose::Final);
    let meshes = scene_meshes(&scene).unwrap();
    let settings = final_settings(&scene, 32, 32, view(), &[]);
    let s = snapshot::snapshot(&scene, &meshes, &settings, &["combined".into()]);
    let m = s
        .materials
        .iter()
        .find(|m| m.materialx.is_some())
        .expect("the patterned surface");
    assert!(m.approximate);
    assert!(matches!(
        m.openpbr.get("base_color"),
        Some(Param::Colour(_))
    ));
}

#[test]
fn an_untouched_scene_renders_the_clay() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    let meshes = scene_meshes(&e.scene).unwrap();
    let settings = final_settings(&e.scene, 16, 16, view(), &[]);
    let s = snapshot::snapshot(&e.scene, &meshes, &settings, &["combined".into()]);
    assert_eq!(s.meshes.len(), 1);
    assert_eq!(s.meshes[0].id, e.scene.items[0].id);
    assert_eq!(s.materials.len(), 1);
    assert!(s.materials[0].materialx.is_none());
    assert!(s.instances.is_empty());
}

/// The maps an imported .usdz material ends up with (Apple's toy biplane,
/// unpacked into `<name>_textures`): a colour map, an ambient occlusion
/// map multiplied over it, and metalness and roughness maps reading one
/// channel each. Each picture is a 4 × 4 PNG of one colour (sRGB bytes),
/// written into `folder`; returns their paths in that order.
pub(super) fn usdz_style_maps(
    e: &mut Editor,
    folder: &std::path::Path,
    colour: [u8; 3],
) -> [std::path::PathBuf; 4] {
    use operandi_core::shader_tree::{BlendMode, Swizzle, TextureEffect};
    std::fs::create_dir_all(folder).unwrap();
    let maps = [
        ("biplane_BaseColor.png", colour, TextureEffect::DiffuseColor),
        ("biplane_AO.png", [255; 3], TextureEffect::DiffuseColor),
        ("biplane_Metallic.png", [0; 3], TextureEffect::Metallic),
        ("biplane_Roughness.png", [128; 3], TextureEffect::Roughness),
    ];
    let mut below = 4;
    maps.map(|(name, rgb, effect)| {
        let path = folder.join(name);
        image::RgbImage::from_pixel(4, 4, image::Rgb(rgb))
            .save(&path)
            .unwrap();
        let layer = e.scene.shader_tree.next_id;
        // Each layer lands above the one before it.
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::Add {
            layer: NewLayer::ImageMap,
            selected: Some(below),
        }))
        .unwrap();
        e.dispatch(Command::ShaderTree(ShaderTreeEdit::SetImage {
            node: layer,
            image: Some((path.to_string_lossy().into_owned(), 4, 4)),
        }))
        .unwrap();
        let mut node = e.scene.shader_tree.get(layer).unwrap().clone();
        let NodeKind::Texture(t) = &mut node.kind else {
            panic!("an image map layer")
        };
        t.effect = effect;
        let TextureSource::ImageMap { settings, .. } = &mut t.source else {
            panic!("an image map")
        };
        if name != "biplane_BaseColor.png" {
            settings.swizzle = Swizzle::Red;
        }
        if name == "biplane_AO.png" {
            // Imported as a linear colour map: a gamma (MX-03).
            settings.gamma = 2.2;
            node.layer.blend = BlendMode::Multiply;
        }
        e.scene.shader_tree.replace(node).unwrap();
        below = layer;
        path
    })
}

#[test]
fn an_imported_usdz_material_keeps_its_maps_in_the_flat_form() {
    // Storm rendered Apple's toy biplane grey: the occlusion layer over
    // the colour and the one-channel data maps had no flat form, so each
    // became a mid-grey constant.
    let dir = temp("usdz-maps");
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    let [colour, _ao, metal, rough] =
        usdz_style_maps(&mut e, &dir.join("biplane_textures"), [200, 30, 20]);
    let scene = e.evaluated(Purpose::Final);
    let meshes = scene_meshes(&scene).unwrap();
    let settings = final_settings(&scene, 16, 16, view(), &[]);
    let s = snapshot::snapshot(&scene, &meshes, &settings, &["combined".into()]);
    let m = &s.materials[s.meshes[0].material];
    let read = |key: &str| match m.openpbr.get(key) {
        Some(Param::Image(r)) => r.clone(),
        other => panic!("{key} isn't an image read: {other:?}"),
    };
    let base = read("base_color");
    assert_eq!(base.image, colour.to_string_lossy());
    assert_eq!(
        (base.channel.as_str(), base.colour_space.as_str()),
        ("rgb", "srgb")
    );
    let metalness = read("base_metalness");
    assert_eq!(metalness.image, metal.to_string_lossy());
    assert_eq!(metalness.channel, "r");
    let roughness = read("specular_roughness");
    assert_eq!(roughness.image, rough.to_string_lossy());
    assert_eq!(roughness.channel, "r");
    // The occlusion layer is left out of the flat form: approximate.
    assert!(m.approximate);
    assert_eq!(s.images.len(), 4);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_snapshot_carries_the_chosen_renderer_s_settings_only() {
    use operandi_core::render_settings::SettingValue;
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap().into();
    let set = |e: &mut Editor, renderer: &str, key: &str, v: SettingValue| {
        e.scene
            .render
            .renderer_settings
            .entry(renderer.into())
            .or_default()
            .insert(key.into(), v);
    };
    set(&mut e, "hydra.storm", "maxLights", SettingValue::Int(4));
    set(
        &mut e,
        "moon.fast",
        "mode",
        SettingValue::Text("quick".into()),
    );
    let snap = |e: &Editor| {
        let meshes = scene_meshes(&e.scene).unwrap();
        let settings = final_settings(&e.scene, 16, 16, view(), &[]);
        snapshot::snapshot(&e.scene, &meshes, &settings, &["combined".into()])
    };
    // Cycles chosen: nothing to send, and the key is left out of the file.
    let s = snap(&e);
    assert!(s.render.renderer_settings.is_empty());
    let dir = temp("renderer-settings");
    ors::write(&s, &dir).unwrap();
    let json = std::fs::read_to_string(dir.join("scene.json")).unwrap();
    assert!(!json.contains("renderer_settings"));
    e.scene.render.renderer = "hydra.storm".into();
    let s = snap(&e);
    assert_eq!(
        s.render.renderer_settings,
        [("maxLights".to_owned(), SettingValue::Int(4))].into()
    );
    ors::write(&s, &dir).unwrap();
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("scene.json")).unwrap()).unwrap();
    assert_eq!(json["render"]["renderer_settings"]["maxLights"], 4);
    let _ = std::fs::remove_dir_all(&dir);
}
