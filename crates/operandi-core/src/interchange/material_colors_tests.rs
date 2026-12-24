//! Shader Tree colours in OBJ, FBX and 3MF files.
use super::*;
use crate::shader_tree::{NodeKind, TextureEffect};

const OBJ: &str = "mtllib paint.mtl\no Body\nv 0 0 0\nv 1 0 0\nv 0 1 0\nv 2 0 0\nv 3 0 0\n\
v 2 1 0\nusemtl Red\nf 1 2 3\nusemtl Blue\nf 4 5 6\n";
const MTL: &str = "newmtl Red\nKd 0.8 0.1 0.05\nnewmtl Blue\nKd 0.1 0.2 0.9\n";

/// Two triangles, red and blue, whose colours live in the Shader Tree.
fn painted() -> (tempfile::TempDir, Scene) {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("paint.obj"), OBJ).unwrap();
    std::fs::write(dir.path().join("paint.mtl"), MTL).unwrap();
    let scene = import(&dir.path().join("paint.obj")).unwrap().scene;
    assert!(
        !scene.materials.contains_key("Red"),
        "the colour is the tree's"
    );
    (dir, scene)
}

#[test]
fn obj_materials_have_the_shader_trees_colours() {
    let (dir, scene) = painted();
    let path = dir.path().join("out.obj");
    let report = export(&path, &scene, ExportFormat::Obj).unwrap();
    let mtl = std::fs::read_to_string(path.with_extension("mtl")).unwrap();
    assert!(mtl.contains("newmtl Red\nKd 0.8 0.1 0.05"), "{mtl}");
    assert!(mtl.contains("newmtl Blue\nKd 0.1 0.2 0.9"), "{mtl}");
    assert!(report.notes.is_empty(), "{:?}", report.notes);
}

#[test]
fn fbx_and_3mf_materials_have_the_shader_trees_colours() {
    let (dir, scene) = painted();
    for format in [ExportFormat::Fbx, ExportFormat::ThreeMf] {
        let path = dir.path().join("out").with_extension(format.extension());
        export(&path, &scene, format).unwrap();
        let read = import(&path).unwrap().scene;
        for (name, want) in [("Red", [0.8, 0.1, 0.05]), ("Blue", [0.1, 0.2, 0.9])] {
            let m = &read.materials[name];
            for (got, want) in m.diffuse_color().iter().zip(want) {
                // 3MF holds eight bits per channel.
                assert!((got - want).abs() < 0.01, "{format:?} {name}: {got} {want}");
            }
        }
    }
}

/// A pattern on the colour can't come along, and the notes name it.
#[test]
fn a_pattern_on_the_colour_is_noted() {
    let (dir, mut scene) = painted();
    let mut next = scene.next_id;
    let red = (scene.shader_tree.nodes.iter())
        .find(|n| matches!(n.kind, NodeKind::Material(_)) && n.parent.is_some())
        .unwrap()
        .id;
    let noise = crate::shader_tree::NewLayer::Procedural(crate::procedural::ProceduralKind::Noise);
    let id = scene.shader_tree.add(noise, Some(red)).unwrap();
    let node = scene.shader_tree.nodes.iter_mut().find(|n| n.id == id);
    if let NodeKind::Texture(t) = &mut node.unwrap().kind {
        t.effect = TextureEffect::DiffuseColor;
    }
    scene.give_layers_locators(&mut next).unwrap();
    let report = export(&dir.path().join("out.obj"), &scene, ExportFormat::Obj).unwrap();
    let said = report.notes.join(" ");
    assert!(said.contains("average colour: "), "{said}");
}
