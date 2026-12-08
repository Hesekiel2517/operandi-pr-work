//! OBJ .mtl materials (obj_mtl.rs, spec obj-mtl-materials-2026-12-06):
//! each definition becomes a Shader Tree material group.
use super::obj_mtl::{MtlDefinition, channels, parse, roughness_for_exponent};
use super::*;
use crate::shader_tree::{MaterialChannels, NodeKind, TagMask, TagType, TextureEffect};
use crate::{Command, Editor};
use std::fs;
use std::path::PathBuf;

fn scratch(name: &str) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "operandi-obj-mtl-{name}-{}-{n}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Four triangles: one before any usemtl, then Paint Red, Chrome and a
/// name the library lacks.
const OBJ: &str = "mtllib bike.mtl\no Body\nv 0 0 0\nv 1 0 0\nv 0 1 0\nv 2 0 0\nv 3 0 0\n\
v 2 1 0\nv 4 0 0\nv 5 0 0\nv 4 1 0\nv 6 0 0\nv 7 0 0\nv 6 1 0\nf 1 2 3\nusemtl Paint Red\n\
f 4 5 6\nusemtl Chrome\nf 7 8 9\nusemtl Missing\nf 10 11 12\n";
/// Paint Red, Chrome, an unused Spare, and an Empty with no statements.
const MTL: &str = "# test library\nnewmtl Paint Red\nKd 0.8 0.1 0.05\nKa 0.2 0.2 0.2\n\
Ns 50\nillum 2\n\nnewmtl Chrome\nKD 0.5 0.5 0.5\n  Ks 0.9 0.9 0.9\nNs 1000\nd 0.25\nTr 0.6\n\
Ni 1.45\nKe 1 1 1\nillum 1\nnewmtl Spare\nunknownword 3\nnewmtl Empty\n# only a comment\n";

/// Write `files` (name, bytes) into a new folder; the path of the first.
fn write(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let dir = scratch(name);
    for (file, bytes) in files {
        let path = dir.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    dir.join(files[0].0)
}

/// The Shader Tree's top-level layer names, top first.
fn top_names(scene: &Scene) -> Vec<String> {
    scene
        .shader_tree
        .children(None)
        .filter(|n| !matches!(n.kind, NodeKind::RenderOutput(_)))
        .map(|n| n.name.clone())
        .collect()
}

/// A material group's name, its Material's name and settings, and its
/// layers' (name, effect, inverted, has a picture), top first.
type Group = (
    String,
    String,
    MaterialChannels,
    Vec<(String, TextureEffect, bool, bool)>,
);

/// The (first, topmost) material group for `tag`.
fn group(scene: &Scene, tag: &str) -> Group {
    let tree = &scene.shader_tree;
    let group = tree
        .nodes
        .iter()
        .find(|n| matches!(&n.kind, NodeKind::Group(g) if g.tag_type == TagType::Material && g.tag == TagMask::Name(tag.into())))
        .unwrap_or_else(|| panic!("no group for {tag}: {:?}", top_names(scene)));
    let children: Vec<_> = tree.children(Some(group.id)).collect();
    let (material_name, material) = children
        .iter()
        .find_map(|n| match &n.kind {
            NodeKind::Material(m) => Some((n.name.clone(), (**m).clone())),
            _ => None,
        })
        .expect("a Material");
    assert!(
        matches!(children.last().unwrap().kind, NodeKind::Material(_)),
        "the Material is at the bottom"
    );
    let layers = children
        .iter()
        .filter_map(|n| match &n.kind {
            NodeKind::Texture(t) => Some((
                n.name.clone(),
                t.effect,
                n.layer.invert,
                matches!(
                    t.source,
                    crate::shader_tree::TextureSource::ImageMap { image: Some(_), .. }
                ),
            )),
            _ => None,
        })
        .collect();
    (group.name.clone(), material_name, material, layers)
}

fn has_group(scene: &Scene, tag: &str) -> bool {
    scene
        .shader_tree
        .nodes
        .iter()
        .any(|n| matches!(&n.kind, NodeKind::Group(g) if g.tag == TagMask::Name(tag.into())))
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// MTL-04, MTL-05, MTL-07: a group per definition with statements, in
/// definition order below the Base Shader, the Base Material kept
/// (MTL-Q02, Jason); a usemtl with no definition gets a plain group below
/// them (MTL-D3, Jason, departing from MTL-08).
#[test]
fn each_definition_becomes_a_group_in_library_order() {
    let path = write(
        "order",
        &[("bike.obj", OBJ.as_bytes()), ("bike.mtl", MTL.as_bytes())],
    );
    let imported = import(&path).unwrap();
    let scene = &imported.scene;
    assert_eq!(
        top_names(scene),
        [
            "Base Shader",
            "Paint Red (Material)",
            "Chrome (Material)",
            "Spare (Material)",
            "Missing (Material)",
            "Base Material"
        ]
    );
    assert!(!has_group(scene, "Empty"));
    let (_, missing_material, missing, layers) = group(scene, "Missing");
    assert_eq!(missing_material, "Material (4)");
    assert_eq!(missing, plain_channels());
    assert!(layers.is_empty());
    let mesh = &scene
        .items
        .iter()
        .find(|i| i.is_mesh() && !i.mesh.faces.is_empty())
        .unwrap()
        .mesh;
    let tags: Vec<&str> = mesh.faces.iter().map(|f| f.material.as_str()).collect();
    assert_eq!(tags, ["", "Paint Red", "Chrome", "Missing"]);
    let (_, red_material, ..) = group(scene, "Paint Red");
    let (_, chrome_material, ..) = group(scene, "Chrome");
    assert_eq!(
        (red_material.as_str(), chrome_material.as_str()),
        ("Material", "Material (2)")
    );
    for tag in ["Paint Red", "Chrome"] {
        let id = scene.shader_tree.material_for_tag(tag).unwrap();
        assert!(matches!(
            scene.shader_tree.get(id).unwrap().kind,
            NodeKind::Material(_)
        ));
    }
    scene.shader_tree.validate().unwrap();
    assert!(imported.notes.is_empty(), "{:?}", imported.notes);
}

/// MTL-12..20: the values each statement sets; the rest stay at a new
/// material's.
#[test]
fn statements_set_the_material_values() {
    let path = write(
        "values",
        &[("bike.obj", OBJ.as_bytes()), ("bike.mtl", MTL.as_bytes())],
    );
    let scene = import(&path).unwrap().scene;
    let (_, _, red, layers) = group(&scene, "Paint Red");
    assert!(layers.is_empty());
    assert_eq!(red.diffuse_color, [0.8, 0.1, 0.05]);
    assert!(close(red.diffuse_amount, 1.));
    // No Ks: white at 50 %.
    assert_eq!(red.specular_color, [1.; 3]);
    assert!(close(red.specular_amount, 0.5));
    assert!(close(red.roughness, 0.635614), "{}", red.roughness);
    // MTL-16: Ka sets the luminous colour at intensity 1.
    assert_eq!(red.luminous_color, [0.2; 3]);
    assert!(close(red.luminous_intensity, 1.));
    assert!(close(red.smoothing, 1.));
    let (_, _, chrome, _) = group(&scene, "Chrome");
    assert_eq!(chrome.diffuse_color, [0.5; 3]);
    assert_eq!(chrome.specular_color, [0.9; 3]);
    assert!(close(chrome.specular_amount, 1.));
    assert!(close(chrome.roughness, 0.203422), "{}", chrome.roughness);
    // d 0.25 with Tr 0.6 after it: Tr is ignored (MTL-17, MTL-18).
    assert!(close(chrome.transparent_amount, 0.75));
    assert!(close(chrome.dissolve, 0.));
    // Ni and Ke change nothing (MTL-20); illum 1 turns smoothing off.
    assert!(close(chrome.refractive_index, 1.));
    assert_eq!(chrome.luminous_color, [1.; 3]);
    assert!(close(chrome.luminous_intensity, 0.));
    assert!(close(chrome.smoothing, 0.));
    // An unknown statement still makes the group, at new-material values.
    assert_eq!(group(&scene, "Spare").2, MaterialChannels::default());
}

/// MTL-16, OI-09: Ignore Ambient Color skips Ka and nothing else; the
/// option comes from the File I/O options.
#[test]
fn ignore_ambient_skips_ka_only() {
    let path = write(
        "ambient",
        &[("bike.obj", OBJ.as_bytes()), ("bike.mtl", MTL.as_bytes())],
    );
    let before = io_options();
    set_io_options(IoOptions {
        obj_ignore_ambient: true,
        ..before.clone()
    });
    let imported = import(&path);
    set_io_options(before);
    let (_, _, red, _) = group(&imported.unwrap().scene, "Paint Red");
    assert_eq!(red.luminous_color, [1.; 3]);
    assert!(close(red.luminous_intensity, 0.));
    assert_eq!(red.diffuse_color, [0.8, 0.1, 0.05]);
}

/// The Material a first Shader Tree edit gives a tag with no stored
/// material: what a plain group (MTL-D3) holds.
fn plain_channels() -> MaterialChannels {
    let mut m = super::obj_mtl::new_material();
    m.copy_from(&crate::Material::default());
    m
}

/// MTL-03 with MTL-D3 (Jason): no mtllib, or a library that isn't there:
/// no error, and a plain group per usemtl name in first-use order, the
/// tree a first edit would make; tags kept. No usemtl: the usual tree.
#[test]
fn no_library_gives_plain_groups() {
    let plain = [
        "Base Shader",
        "Paint Red (Material)",
        "Chrome (Material)",
        "Missing (Material)",
        "Base Material",
    ];
    let bare = OBJ.replace("mtllib bike.mtl\n", "");
    let path = write("bare", &[("bare.obj", bare.as_bytes())]);
    let imported = import(&path).unwrap();
    assert_eq!(top_names(&imported.scene), plain);
    assert_eq!(group(&imported.scene, "Chrome").2, plain_channels());
    assert!(imported.notes.is_empty(), "{:?}", imported.notes);
    let path = write("missing", &[("missing.obj", OBJ.as_bytes())]);
    let imported = import(&path).unwrap();
    assert_eq!(top_names(&imported.scene), plain);
    assert!(imported.notes.is_empty(), "{:?}", imported.notes);
    let untagged = bare.replace("usemtl ", "# usemtl ");
    let path = write("untagged", &[("untagged.obj", untagged.as_bytes())]);
    assert!(import(&path).unwrap().scene.shader_tree.is_default());
}

/// MTL-D3: the plain groups match what the first Shader Tree edit used to
/// make for the same tags, apart from their names.
#[test]
fn plain_groups_match_a_first_edit() {
    let bare = OBJ.replace("mtllib bike.mtl\n", "");
    let path = write("first-edit", &[("bare.obj", bare.as_bytes())]);
    let imported = import(&path).unwrap().scene;
    let mut lazy = imported.clone();
    lazy.shader_tree = Scene::default().shader_tree;
    let mapped = lazy.render_shader_tree().into_owned();
    for tag in ["Paint Red", "Chrome", "Missing"] {
        let id = mapped.material_for_tag(tag).unwrap();
        let NodeKind::Material(m) = &mapped.get(id).unwrap().kind else {
            panic!("a Material");
        };
        assert_eq!(group(&imported, tag).2, **m, "{tag}");
    }
}

/// MTL-01, MTL-02: only the mtllib's file name counts, beside the OBJ;
/// several mtllib lines are all read, the first file's groups on top;
/// `mtllib a.mtl b.mtl` is one file name.
#[test]
fn libraries_are_found_by_file_name_beside_the_obj() {
    let obj = OBJ.replace(
        "mtllib bike.mtl",
        "mtllib sub/first.mtl\nmtllib second.mtl\nmtllib first.mtl second.mtl",
    );
    let path = write(
        "libraries",
        &[
            ("bike.obj", obj.as_bytes()),
            ("first.mtl", b"newmtl One\nKd 1 0 0\n"),
            ("second.mtl", b"newmtl Two\nKd 0 1 0\n"),
            ("sub/first.mtl", b"newmtl Wrong\nKd 0 0 1\n"),
        ],
    );
    let scene = import(&path).unwrap().scene;
    assert_eq!(
        top_names(&scene),
        [
            "Base Shader",
            "One (Material)",
            "Two (Material)",
            "Paint Red (Material)",
            "Chrome (Material)",
            "Missing (Material)",
            "Base Material"
        ]
    );
    let only_sub = write(
        "only-sub",
        &[
            ("bike.obj", obj.as_bytes()),
            ("sub/first.mtl", b"newmtl Wrong\nKd 0 0 1\n"),
        ],
    );
    assert!(!has_group(&import(&only_sub).unwrap().scene, "Wrong"));
}

/// MTL-04, MTL-06: a name defined twice gives two groups, the second
/// named "(2)", the first above it.
#[test]
fn a_name_defined_twice_gives_two_groups() {
    let mtl = "newmtl Mid\nKd 1 0 0\nnewmtl Mid\nKd 0 1 0\n";
    let path = write(
        "twice",
        &[("bike.obj", OBJ.as_bytes()), ("bike.mtl", mtl.as_bytes())],
    );
    let scene = import(&path).unwrap().scene;
    assert_eq!(
        top_names(&scene),
        [
            "Base Shader",
            "Mid (Material)",
            "Mid (Material) (2)",
            "Paint Red (Material)",
            "Chrome (Material)",
            "Missing (Material)",
            "Base Material"
        ]
    );
    assert_eq!(group(&scene, "Mid").2.diffuse_color, [1., 0., 0.]);
}

/// A 2×1 PNG.
fn png() -> Vec<u8> {
    let img = image::RgbImage::from_pixel(2, 1, image::Rgb([200, 50, 10]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// MTL-21..27: the five map kinds make image layers above the Material,
/// the last line on top, map_d inverted; options skipped, spaces and `\`
/// in paths fine; a missing picture still makes its layer, "(none)
/// (Image)"; one picture named twice is one image; bump/norm/map_Ns make
/// none. Each layer has its Texture Locator.
#[test]
fn map_lines_make_image_layers() {
    let mtl = "newmtl Paint Red\nKd 1 1 1\nmap_Kd -s 2 2 1 -bm 0.5 tex\\red paint.png\n\
map_Ks red paint.png\nmap_d alpha.png\nmap_bump -bm 2 gone.png\nmap_Ka red paint.png\n\
bump b.png\nnorm n.png\nmap_Ns n.png\nmap_Ke e.png\n";
    let picture = png();
    let path = write(
        "maps",
        &[
            ("bike.obj", OBJ.as_bytes()),
            ("bike.mtl", mtl.as_bytes()),
            ("tex/red paint.png", &picture),
            ("red paint.png", &picture),
            ("alpha.png", &picture),
        ],
    );
    let imported = import(&path).unwrap();
    let scene = &imported.scene;
    let (_, _, material, layers) = group(scene, "Paint Red");
    // The maps don't change the material's own values (MTL-22).
    assert_eq!(material.diffuse_color, [1.; 3]);
    let expected = [
        ("red paint", TextureEffect::LuminousColor, false, true),
        ("(none)", TextureEffect::Bump, false, false),
        ("alpha", TextureEffect::TransparentAmount, true, true),
        ("red paint", TextureEffect::SpecularColor, false, true),
        ("red paint", TextureEffect::DiffuseColor, false, true),
    ];
    assert_eq!(layers.len(), 5, "{layers:?}");
    for (got, (stem, effect, inverted, picture)) in layers.iter().zip(expected) {
        assert!(got.0.starts_with(&format!("{stem} (Image)")), "{layers:?}");
        assert_eq!(
            (got.1, got.2, got.3),
            (effect, inverted, picture),
            "{layers:?}"
        );
    }
    let names: std::collections::BTreeSet<&str> = layers.iter().map(|l| l.0.as_str()).collect();
    assert_eq!(names.len(), 5, "layer names are unique: {layers:?}");
    // Two picture files (tex/red paint.png, red paint.png) plus alpha.png.
    assert_eq!(scene.images.len(), 3, "{:?}", scene.images);
    // Every image layer has its locator, "<layer> (Texture)".
    for n in &scene.shader_tree.nodes {
        if let NodeKind::Texture(t) = &n.kind {
            let locator = scene.item(t.locator.expect("a locator")).unwrap();
            assert_eq!(locator.name, format!("{} (Texture)", n.name));
        }
    }
    assert!(imported.notes.is_empty(), "{:?}", imported.notes);
}

/// MTL-28: Import as Static Mesh makes the same groups.
#[test]
fn static_mesh_import_gets_the_same_groups() {
    let path = write(
        "static",
        &[("bike.obj", OBJ.as_bytes()), ("bike.mtl", MTL.as_bytes())],
    );
    let plain = import(&path).unwrap().scene;
    let before = io_options();
    set_io_options(IoOptions {
        obj_static_mesh: true,
        ..before.clone()
    });
    let imported = import(&path);
    set_io_options(before);
    let scene = imported.unwrap().scene;
    assert!(scene.items.iter().any(|i| i.common.static_mesh));
    assert_eq!(top_names(&scene), top_names(&plain));
    assert_eq!(group(&scene, "Chrome"), group(&plain, "Chrome"));
}

/// File > Import into a scene: the groups come in the one Import step; a
/// tag that already has a group keeps it (MTL-I2, provisional). Undo
/// takes them away; save and reopen keeps them.
#[test]
fn importing_into_a_scene_brings_the_groups() {
    let path = write(
        "into",
        &[("bike.obj", OBJ.as_bytes()), ("bike.mtl", MTL.as_bytes())],
    );
    let mut e = Editor::default();
    let mine = crate::Material {
        color: [0., 0., 1.],
        ..Default::default()
    };
    e.scene
        .shader_tree
        .ensure_material("Chrome", &mine)
        .unwrap();
    let before = e.scene.clone();
    let scene = import(&path).unwrap().scene;
    e.dispatch(Command::ImportScene {
        scene: Box::new(scene),
    })
    .unwrap();
    assert_eq!(
        group(&e.scene, "Paint Red").2.diffuse_color,
        [0.8, 0.1, 0.05]
    );
    assert_eq!(group(&e.scene, "Chrome").2.diffuse_color, [0., 0., 1.]);
    let file = path.with_file_name("saved.opscene");
    crate::persistence::save(&file, &e.scene).unwrap();
    let back = crate::persistence::load(&file).unwrap();
    assert_eq!(group(&back, "Paint Red"), group(&e.scene, "Paint Red"));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.shader_tree, before.shader_tree);
}

/// Operandi's own OBJ export with its .mtl comes back with the same
/// diffuse colour.
#[test]
fn own_export_round_trips_the_diffuse_colour() {
    let dir = scratch("round-trip");
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    let mut mesh = crate::Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 0).unwrap();
    for f in mesh.faces.iter_mut() {
        f.material = "Teal".into();
    }
    scene.items.last_mut().unwrap().mesh = mesh.into();
    scene.materials.insert(
        "Teal".into(),
        crate::Material {
            color: [0.1, 0.5, 0.4],
            diffuse: 1.,
            ..Default::default()
        },
    );
    let path = dir.join("teal.obj");
    export(&path, &scene, ExportFormat::Obj).unwrap();
    let back = import(&path).unwrap().scene;
    let (_, _, teal, _) = group(&back, "Teal");
    for (a, b) in teal.diffuse_color.iter().zip([0.1, 0.5, 0.4]) {
        assert!((a - b).abs() < 1e-6, "{:?}", teal.diffuse_color);
    }
}

/// MTL-11, MTL-13, MTL-24, MTL-25: .mtl reading.
#[test]
fn mtl_lines_read_as_written() {
    let definitions = parse(
        "Kd 1 0 0\nnewmtl two words  # note\nKd 0.5\nnewmtl\nKd 0 1 0\n\
newmtl B\r\nKD 0.1 0.2 0.3\r\n\tmap_Kd -o 0.5 0.5 -clamp on \"q.png\"\r\nmap_KD -mm 0 1 sub\\t x.png\r\n",
    );
    let names: Vec<&str> = definitions.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["two words", "B"]);
    // One number isn't a colour.
    assert_eq!(definitions[0].kd, None);
    let b = &definitions[1];
    assert_eq!(b.kd, Some([0.1, 0.2, 0.3]));
    let paths: Vec<&str> = b.maps.iter().map(|m| m.path.as_str()).collect();
    assert_eq!(paths, ["\"q.png\"", "sub\\t x.png"]);
}

/// MTL-15's curve, and the clamping into Operandi's ranges (MTL-I1).
#[test]
fn exponent_to_roughness() {
    for (ns, r) in [
        (0., 1.),
        (0.25, 1.4),
        (1., 1.2),
        (5., 0.967807),
        (250., 0.403422),
        (4096., 0.),
        (5000., -0.028771),
    ] {
        assert!(close(roughness_for_exponent(ns), r), "{ns}");
    }
    let wild = MtlDefinition {
        ns: Some(0.25),
        kd: Some([2., 1.5, 0.5]),
        ..Default::default()
    };
    let m = channels(&wild, false);
    assert!(close(m.roughness, 1.));
    assert_eq!(m.diffuse_color, [1., 1., 0.5]);
    let low = MtlDefinition {
        ns: Some(5000.),
        ..Default::default()
    };
    assert!(close(channels(&low, false).roughness, 0.));
}

/// The OBJ reader notes mtllib lines while counting, each once, in file
/// order.
#[test]
fn mtllib_lines_come_in_file_order_once() {
    let text = format!("{OBJ}usemtl Glass\nf 1 2 3\nmtllib more.mtl\nmtllib bike.mtl\n");
    let mut notes = Vec::new();
    let (_, statements) = super::obj_read::read_watched(
        text.as_bytes(),
        "t",
        super::obj_read::ObjItems::Meshes { groups: false },
        true,
        &mut notes,
        Steps::none(),
    )
    .unwrap();
    assert_eq!(statements.libraries, ["bike.mtl", "more.mtl"]);
}

/// MTL-D3: the usemtl names the reader notes while counting are the ones
/// polygons carry, in first-use order, however the file is cut into
/// pieces; a name switched away from before any polygon is left out.
#[test]
fn used_material_names_match_the_polygons_at_any_piece_size() {
    let text = format!(
        "{OBJ}usemtl Unused\nusemtl \nf 1 2 3\nusemtl Chrome\nf 1 2 3\nusemtl Glass\n\
g tail\nf 1 2 3\nusemtl Last\n"
    );
    let bytes = text.as_bytes();
    let mut notes = Vec::new();
    let mesh = &super::obj_read::read_in_pieces(
        bytes,
        "t",
        super::obj_read::ObjItems::Meshes { groups: false },
        true,
        &mut notes,
        bytes.len(),
        Steps::none(),
    )
    .unwrap()[0];
    let mut expected: Vec<String> = Vec::new();
    for face in &mesh.faces {
        if !face.material.is_empty() && !expected.contains(&face.material) {
            expected.push(face.material.clone());
        }
    }
    assert_eq!(expected, ["Paint Red", "Chrome", "Missing", "Glass"]);
    for piece_bytes in 1..=bytes.len() {
        let statements = super::obj_read::statements_in_pieces(bytes, piece_bytes).unwrap();
        assert_eq!(statements.materials, expected, "pieces of {piece_bytes}");
    }
}
