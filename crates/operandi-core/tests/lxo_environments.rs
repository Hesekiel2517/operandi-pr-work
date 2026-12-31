//! Environments in LXO scenes (`lxo/environment_import.rs`, #3050): the
//! environment, its material and its pictures come in, and what can't is
//! listed.
use super::lxo_textures::Set::{N, T};
use super::lxo_textures::{File, Set, folder, left_out, picture, text};
use glam::DVec3;
use operandi_core::environment::{Environment, EnvironmentType, RayKind};
use operandi_core::lxo::{self, Candidate, Control};
use operandi_core::shader_tree::{NodeKind, Projection, TextureEffect, TextureSource};
use operandi_core::sky_placement::SkyReading;
use operandi_core::{Command, Editor, persistence};
use std::path::Path;

/// Environment 200 with its material 201 at the bottom.
fn sky(f: &mut File, settings: &[(&str, Set)], material: &[(&str, Set)]) {
    f.item("environment", "Studio", 200, &[], settings);
    f.item(
        "envMaterial",
        "Sky Colors",
        201,
        &[("parent", 200, 0)],
        material,
    );
}

/// Picture `file` as layer `id` of environment 200, at `place`.
fn sky_picture(f: &mut File, id: u32, name: &str, place: u32, file: &str, projection: &str) {
    f.item(
        "imageMap",
        name,
        id,
        &[
            ("parent", 200, place),
            ("shadeLoc", id + 100, 0),
            ("shadeLoc", id + 200, 0),
        ],
        &[("effect", T("envColor")), ("opacity", N(0.5))],
    );
    f.item(
        "txtrLocator",
        "",
        id + 100,
        &[],
        &[("projType", T(projection)), ("projAxis", N(1.))],
    );
    f.item(
        "videoStill",
        name,
        id + 200,
        &[],
        &[("filename", T(file)), ("colorspace", T("(default)"))],
    );
}

fn environments(c: &Candidate) -> Vec<(&str, &Environment)> {
    let items = c.scene.items.iter();
    items
        .filter_map(|i| Some((i.name.as_str(), &**i.environment.as_ref()?)))
        .collect()
}
fn names(e: &Environment) -> Vec<&str> {
    e.layers.iter().map(|n| n.name.as_str()).collect()
}

/// The environment's switches and Intensity, and its material's colours.
#[test]
fn an_environment_keeps_its_settings() {
    let mut f = File::with_paint();
    sky(
        &mut f,
        &[("radiance", N(0.5)), ("visCam", N(0.)), ("visRefr", N(1.))],
        &[
            ("type", T("grad2")),
            ("zenColor.R", N(0.125)),
            ("nadColor.B", N(0.25)),
            ("skyExp", N(8.)),
            ("opacity", N(0.75)),
        ],
    );
    let c = f.import();
    let found = environments(&c);
    assert_eq!(found.len(), 1);
    let (name, e) = found[0];
    assert_eq!((name, e.intensity), ("Studio", 0.5));
    assert!(!e.visible_to_camera && e.visible_to_refraction && e.visible_to_reflection);
    let m = &e.material;
    assert_eq!((m.name.as_str(), m.layer.opacity), ("Sky Colors", 0.75));
    assert_eq!(m.settings.kind, EnvironmentType::TwoColor);
    assert_eq!(m.settings.zenith, [0.125, 0.9, 0.9]);
    assert_eq!(m.settings.nadir, [0.03, 0.03, 0.25]);
    assert_eq!(
        (m.settings.sky_exponent, m.settings.ground_exponent),
        (8., 4.)
    );
}

/// #3050: the picture comes in above the material with its file, and is
/// what a renderer is given; it survives saving, importing and undo.
#[test]
fn an_environment_picture_comes_in() {
    let dir = folder("environment");
    picture(&dir.join("scene/files/ball.png"), 64, 64);
    let mut f = File::with_paint();
    sky(&mut f, &[], &[]);
    sky_picture(&mut f, 210, "Ball", 1, "files/ball.png", "lightprobe");
    let path = dir.join("scene/test.lxo");
    std::fs::write(&path, f.bytes()).unwrap();
    let c = lxo::load(&path, &mut Control::new(&mut |_| true)).unwrap();
    c.scene.validate().unwrap();

    let (_, e) = environments(&c)[0];
    assert_eq!(names(e), ["Ball"]);
    let NodeKind::Texture(t) = &e.layers[0].kind else {
        panic!("a picture layer");
    };
    assert_eq!(t.effect, TextureEffect::EnvironmentColor);
    assert_eq!(e.layers[0].layer.opacity, 0.5);
    let TextureSource::ImageMap { image, .. } = &t.source else {
        panic!("a picture");
    };
    let image = c.scene.image(image.expect("an image")).unwrap();
    assert_eq!(Path::new(&image.path), dir.join("scene/files/ball.png"));
    let locator = c.scene.texture_locator(t.locator.unwrap()).unwrap();
    assert_eq!(
        (locator.projection, locator.axis),
        (Projection::LightProbe, 1)
    );
    assert_eq!(left_out(&c, "imageMap"), 0, "{:?}", c.report.omissions);

    let saved = persistence::encode(&c.scene).unwrap();
    let opened = persistence::decode(&saved).unwrap();
    let again = opened.items.iter().find_map(|i| i.environment.as_ref());
    assert_eq!(again.map(|e| &**e), Some(e));

    let mut editor = Editor::default();
    let before = editor.scene.clone();
    editor
        .dispatch(Command::ImportScene {
            scene: Box::new(c.scene.clone()),
        })
        .unwrap();
    editor.scene.validate().unwrap();
    editor.dispatch(Command::Undo).unwrap();
    assert!(editor.scene == before);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Layers keep their order, an empty effect is Environment Color, and what
/// an environment can't hold is listed.
#[test]
fn environment_layers_keep_their_order() {
    let mut f = File::with_paint();
    sky(&mut f, &[], &[]);
    let constant = |f: &mut File, id, name, place, effect| {
        f.item(
            "constant",
            name,
            id,
            &[("parent", 200, place)],
            &[("effect", T(effect)), ("color.R", N(1.))],
        );
    };
    constant(&mut f, 220, "Low", 1, "");
    constant(&mut f, 221, "High", 3, "envColor");
    constant(&mut f, 222, "Rough", 2, "rough");
    f.item("mask", "Group", 223, &[("parent", 200, 4)], &[]);
    f.item(
        "constant",
        "Inside",
        224,
        &[("parent", 223, 0)],
        &[("effect", T("envColor"))],
    );
    let c = f.import();
    let (_, e) = environments(&c)[0];
    assert_eq!(names(e), ["High", "Low"]);
    assert_eq!(left_out(&c, "a surface effect"), 1);
    assert_eq!(left_out(&c, "mask layers"), 1);
    assert_eq!(left_out(&c, "inside a layer that was left out"), 1);
}

/// Our material is always the lowest layer: what an opaque one hid stays
/// out, and an environment without one is black under its layers.
#[test]
fn the_material_is_the_lowest_layer() {
    let mut f = File::with_paint();
    f.item("environment", "Studio", 200, &[], &[]);
    f.item("envMaterial", "Top", 201, &[("parent", 200, 1)], &[]);
    f.item(
        "constant",
        "Hidden",
        202,
        &[("parent", 200, 0)],
        &[("effect", T("envColor"))],
    );
    f.item("environment", "Bare", 300, &[], &[]);
    f.item(
        "constant",
        "Only",
        301,
        &[("parent", 300, 0)],
        &[("effect", T("envColor"))],
    );
    let c = f.import();
    let found = environments(&c);
    let [bare, studio] = found[..] else {
        panic!("two environments: {found:?}");
    };
    assert_eq!((bare.0, studio.0), ("Bare", "Studio"));
    assert_eq!(names(studio.1), Vec::<&str>::new());
    assert_eq!(left_out(&c, "below the Environment Material"), 1);
    assert!(!bare.1.material.layer.enable);
    assert_eq!(names(bare.1), ["Only"]);
}

/// LEV-60, 61: the last link from the Environments folder is on top;
/// without links it is the environment that comes first in the file.
#[test]
fn the_top_environment_shows() {
    let shown = |links: &[u32]| {
        let mut f = File::with_paint();
        let links: Vec<_> = links.iter().map(|id| ("localShader", *id, 0)).collect();
        let mut tag = b"CUE ".to_vec();
        text(&mut tag, "envShaders");
        f.item_with("shaderFolder", "", 90, &links, &[], &[(*b"ITAG", tag)]);
        for (id, name) in [(200, "First"), (300, "Second"), (400, "Third")] {
            f.item("environment", name, id, &[], &[]);
        }
        let c = f.import();
        let top = c.scene.environment_for(RayKind::Camera).unwrap();
        top.name.clone()
    };
    assert_eq!(shown(&[]), "First");
    assert_eq!(shown(&[200, 300]), "Second");
    assert_eq!(shown(&[400, 300, 200]), "First");
    assert_eq!(shown(&[200, 300, 400]), "Third");
}

/// LEV-31: a number the item record only marks as a place doesn't count;
/// the starting value does. An unmarked one counts.
#[test]
fn marked_numbers_in_the_record_do_not_count() {
    let intensity = |kind: u16| {
        let mut f = File::with_paint();
        let mut record = f.channel("radiance").to_be_bytes().to_vec();
        record.extend(kind.to_be_bytes());
        record.extend(0.25f32.to_be_bytes());
        f.item_with(
            "environment",
            "Studio",
            200,
            &[],
            &[],
            &[(*b"CHAN", record)],
        );
        environments(&f.import())[0].1.intensity
    };
    assert_eq!(intensity(0x02), 0.25);
    assert_eq!(intensity(0x22), 1.);
}

/// A scene with no Render tree still brings its environment.
#[test]
fn an_environment_comes_in_without_a_render_tree() {
    let mut f = File::default();
    f.item("mesh", "Body", 1, &[], &[]);
    sky(&mut f, &[("radiance", N(2.))], &[]);
    let c = f.import();
    assert_eq!(environments(&c)[0].1.intensity, 2.);
}

fn fixture(name: &str) -> std::path::PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lxo-environments");
    folder.join(name)
}

fn load(name: &str) -> Candidate {
    lxo::load(&fixture(name), &mut Control::new(&mut |_| true)).unwrap()
}

/// How far a render read back from 32-bit pictures may be off.
const RENDER_ERROR: f64 = 2e-3;

/// LEV-10 to 21: in four small scenes, both projections with the locator
/// untouched and turned, every checked direction sees the picture point
/// the reference's own render saw.
#[test]
fn skies_lie_where_the_reference_puts_them() {
    let text = std::fs::read_to_string(fixture("checked-directions.json")).unwrap();
    let checked: serde_json::Value = serde_json::from_str(&text).unwrap();
    let files = checked["files"].as_object().unwrap();
    assert_eq!(files.len(), 4);
    for (name, seen) in files {
        let c = load(name);
        let sky = c.scene.environment_sky(RayKind::Camera);
        let sky = sky.unwrap_or_else(|| panic!("{name} has a sky"));
        let probe = name.contains("probe");
        assert_eq!(sky.reading == SkyReading::AngularMap, probe, "{name}");
        for point in seen.as_array().unwrap() {
            let number = |v: &serde_json::Value| v.as_f64().unwrap();
            let d = DVec3::new(
                number(&point["d"][0]),
                number(&point["d"][1]),
                number(&point["d"][2]),
            );
            let [u, v] = sky.reading.uv(sky.to_image, d);
            let across = (u - number(&point["u"])).abs();
            // A latitude-longitude picture's sides meet, and near a pole
            // u says little.
            let level = if probe { 1. } else { d.x.hypot(d.z) };
            let across = across.min(1. - across) * level;
            let down = (v - number(&point["v"])).abs();
            assert!(
                across < RENDER_ERROR && down < RENDER_ERROR,
                "{name} {d}: ({u}, {v}) for {point}"
            );
        }
        assert_eq!(left_out(&c, "sky"), 0, "{:?}", c.report.omissions);
    }
}

/// A sky from an LXO scene keeps lying as measured when saved; one made
/// here never gets the marker, so old scenes and new skies stay as they are.
#[test]
fn a_measured_sky_survives_saving() {
    let c = load("env-probe-turned.lxo");
    let saved = persistence::encode(&c.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&saved).unwrap();
    let needs = operandi_core::scene_features::version_of("measured_skies").unwrap();
    assert!(doc["version"].as_u64().unwrap() >= u64::from(needs));
    let opened = persistence::decode(&saved).unwrap();
    assert_eq!(
        opened.environment_sky(RayKind::Camera),
        c.scene.environment_sky(RayKind::Camera)
    );

    let mut own = Editor::default();
    let set = Command::SetEnvironmentImage {
        path: "/hdri/sky.hdr".into(),
        width: 64,
        height: 32,
        item: None,
    };
    own.dispatch(set).unwrap();
    let sky = own.scene.environment_sky(RayKind::Camera).unwrap();
    assert_eq!(sky.reading, SkyReading::LatLong);
    assert_eq!(sky.to_image, glam::DMat3::IDENTITY);
}

/// LEV-50: importing into an open scene adds the sky below the scene's own,
/// which keeps showing; without one of its own it shows.
#[test]
fn importing_keeps_the_scenes_own_sky() {
    let import = |editor: &mut Editor| {
        let scene = Box::new(load("env-probe.lxo").scene);
        editor.dispatch(Command::ImportScene { scene }).unwrap();
        editor.scene.validate().unwrap();
    };
    let mut editor = Editor::default();
    let set = Command::SetEnvironmentImage {
        path: "/hdri/own.hdr".into(),
        width: 64,
        height: 32,
        item: None,
    };
    editor.dispatch(set).unwrap();
    let shown = |e: &Editor| e.scene.environment_for(RayKind::Camera).map(|i| i.id);
    let own = shown(&editor);
    let before = editor.scene.environments().count();
    import(&mut editor);
    assert_eq!(shown(&editor), own);
    assert_eq!(editor.scene.environments().count(), before + 1);

    let mut bare = Editor::default();
    bare.scene.items.retain(|i| i.environment.is_none());
    import(&mut bare);
    let sky = bare.scene.environment_sky(RayKind::Camera);
    assert_eq!(sky.unwrap().reading, SkyReading::AngularMap);
}
