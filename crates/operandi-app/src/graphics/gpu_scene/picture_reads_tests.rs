use super::*;
use operandi_core::shader_eval::Ch;
use operandi_core::shader_tree::{NewLayer, NodeKind, TextureEffect, TextureSource};

/// Image 5's grey, stored as 64 of 255.
const STORED: u8 = 64;
const NUMBER: f64 = STORED as f64 / 255.;

fn decoded() -> f64 {
    f64::from(eframe::egui::ecolor::linear_f32_from_gamma_u8(STORED))
}

/// A box whose Material carries one texture layer per `layers`, bottom to
/// top: image 5 on an effect, or a white Constant (`None`) on it.
fn scene_with(
    path: &str,
    colorspace: ImageColorspace,
    layers: &[(TextureEffect, bool)],
) -> operandi_core::Scene {
    let mut scene = operandi_core::Scene::default();
    scene.new_mesh().unwrap();
    let mut mesh = operandi_core::Mesh::box_mesh(glam::DVec3::ZERO, glam::DVec3::ONE, 1).unwrap();
    for f in &mut mesh.faces {
        let n = f.vertices.len();
        f.uv = Some(
            (0..n)
                .map(|k| glam::DVec2::splat(k as f64 * 0.25))
                .collect(),
        );
    }
    scene.active_mut().unwrap().mesh = mesh.into();
    scene.images.push(operandi_core::backdrop::SceneImage {
        id: 5,
        name: "grey".into(),
        path: path.into(),
        width: 1,
        height: 1,
        colorspace,
        sequence: None,
    });
    let tree = &mut scene.shader_tree;
    let is_material =
        |n: &&operandi_core::shader_tree::Node| matches!(n.kind, NodeKind::Material(_));
    let base = tree.nodes.iter().find(is_material).unwrap().id;
    let mut above = base;
    for (effect, picture) in layers {
        above = tree.add(NewLayer::Constant, Some(above)).unwrap();
        let mut node = tree.get(above).unwrap().clone();
        if let NodeKind::Texture(t) = &mut node.kind {
            t.effect = *effect;
            t.source = if *picture {
                TextureSource::ImageMap {
                    image: Some(5),
                    settings: Default::default(),
                }
            } else {
                TextureSource::Constant {
                    color: [1.; 3],
                    value: 1.,
                }
            };
        }
        let at = tree.nodes.iter().position(|n| n.id == above).unwrap();
        tree.nodes[at] = node;
    }
    scene
}

fn grey() -> ImageData {
    ImageData::new(1, 1, vec![STORED, STORED, STORED, 255])
}

/// What the box's `ch` comes to with image 5 showing `data`.
fn value(scene: &operandi_core::Scene, data: ImageData, ch: Ch) -> f64 {
    let data = Arc::new(data);
    let looks = MaterialLooks::with_images(scene, |_| Some(data.clone()));
    let item = scene.items.iter().find(|i| i.is_mesh()).unwrap();
    let tag = &item.mesh.faces[0].material;
    let surface = looks.surface(item.id, tag, None, 0).unwrap();
    surface.get(ch).eval(&|id, _| looks.image_average(id, true))[0]
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} is not {b}");
}

/// Numbers are read as they are stored, as Cycles reads them; colours are
/// decoded from sRGB as before.
#[test]
fn a_number_effect_reads_the_stored_number_and_a_colour_decodes() {
    let read = |effect, ch| {
        let scene = scene_with("grey.png", ImageColorspace::Default, &[(effect, true)]);
        value(&scene, grey(), ch)
    };
    near(read(TextureEffect::Roughness, Ch::Roughness), NUMBER);
    near(
        read(TextureEffect::DiffuseAmount, Ch::DiffuseAmount),
        NUMBER,
    );
    near(read(TextureEffect::Normal, Ch::NormalMap), NUMBER);
    near(
        read(TextureEffect::DiffuseColor, Ch::DiffuseColor),
        decoded(),
    );
}

/// A Layer Mask folds into the colour it masks, and is still a number: a
/// white layer under a mask of `NUMBER` on black shows that much white.
#[test]
fn a_layer_mask_covers_by_the_stored_number() {
    let mut scene = scene_with(
        "grey.png",
        ImageColorspace::Default,
        &[
            (TextureEffect::LayerMask, true),
            (TextureEffect::DiffuseColor, false),
        ],
    );
    for n in &mut scene.shader_tree.nodes {
        if let NodeKind::Material(m) = &mut n.kind {
            m.diffuse_color = [0.; 3];
            m.diffuse_amount = 1.;
        }
    }
    near(value(&scene, grey(), Ch::DiffuseColor), NUMBER);
}

/// The image's Colorspace wins over what it drives (RP-02).
#[test]
fn an_image_colorspace_overrides_the_effect() {
    use ImageColorspace::{Linear, Raw, Srgb};
    for (space, expected) in [(Raw, NUMBER), (Linear, NUMBER), (Srgb, decoded())] {
        for (effect, ch) in [
            (TextureEffect::DiffuseColor, Ch::DiffuseColor),
            (TextureEffect::Roughness, Ch::Roughness),
        ] {
            let scene = scene_with("grey.png", space, &[(effect, true)]);
            near(value(&scene, grey(), ch), expected);
        }
    }
}

/// A float file holds linear numbers: neither a colour nor a number
/// decodes them. A painted float image is stored through the sRGB curve,
/// so decoding gives its numbers back whatever reads it.
#[test]
fn float_pictures_give_their_own_numbers() {
    for (effect, ch) in [
        (TextureEffect::DiffuseColor, Ch::DiffuseColor),
        (TextureEffect::Roughness, Ch::Roughness),
    ] {
        let scene = scene_with("Grey.EXR", ImageColorspace::Default, &[(effect, true)]);
        near(value(&scene, grey(), ch), NUMBER);
        let painted = ImageData {
            encoded_linear: true,
            ..grey()
        };
        near(value(&scene, painted, ch), decoded());
    }
}

/// A picture read both ways takes a texture for each, from one set of
/// pixels; a picture that can't be read is mid grey either way.
#[test]
fn a_picture_read_both_ways_has_two_textures() {
    let dir = std::env::temp_dir().join(format!("operandi-plain-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("grey.png");
    image::RgbaImage::from_pixel(2, 2, image::Rgba([STORED, STORED, STORED, 255]))
        .save(&path)
        .unwrap();
    let scene = scene_with(
        &path.to_string_lossy(),
        ImageColorspace::Default,
        &[
            (TextureEffect::DiffuseColor, true),
            (TextureEffect::Roughness, true),
        ],
    );
    let mut resident = Resident::default();
    resident.sync_materials(&scene, false);
    let item = scene.items.iter().find(|i| i.is_mesh()).unwrap();
    let matrix = scene.world_matrix(item.id).unwrap();
    resident.item(item, matrix, None, None, &scene.smoothing);
    let m = resident.gpu_materials().unwrap();
    let stack = |place: &[u32; 2]| m.stacks[place[0] as usize];
    let mut plain: Vec<bool> = m.places.iter().map(|p| stack(p).plain).collect();
    plain.sort();
    assert_eq!(plain, [false, true]);
    assert!(
        Arc::ptr_eq(&m.images[0], &m.images[1]),
        "one read of the file"
    );
    std::fs::remove_dir_all(&dir).unwrap();

    let gone = ImageData::unreadable();
    let scene = scene_with(
        "gone.png",
        ImageColorspace::Default,
        &[(TextureEffect::Roughness, true)],
    );
    near(value(&scene, gone, Ch::Roughness), 0.5);
}

/// A painted rectangle recounts both averages to what a fresh read gives.
#[test]
fn a_patch_recounts_the_plain_average() {
    let white = vec![255; 4 * 80 * 80];
    let patch = ((70, 3, 71, 4), vec![STORED; 16]);
    let patched = Arc::new(ImageData::new(80, 80, white)).patched(&[patch]);
    let fresh = ImageData::new(80, 80, patched.rgba.clone());
    assert!(fresh.plain_average[0] < 1.);
    for plain in [false, true] {
        let (a, b) = (patched.average_as(plain), fresh.average_as(plain));
        for (a, b) in a.unwrap().into_iter().zip(b.unwrap()) {
            near(a, b);
        }
    }
}
