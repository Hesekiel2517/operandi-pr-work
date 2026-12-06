//! Renaming a material in the Shader Tree renames its tag (GitHub #299).
//! Acceptance criteria:
//!
//! 1. Renaming the Material Group named after tag `Paint` renames the tag on
//!    its polygons, the group's mask, its `Paint Material` layer and the
//!    stored material; the polygon statistics list the new name.
//! 2. Undo puts every one of them back; redo renames again.
//! 3. An empty name, the default material's name or another material's
//!    name is refused and changes nothing.
//! 4. A group whose name differs from its tag isn't a material name:
//!    RenameMaterial refuses it (the panel renames only its label).
use glam::DVec3;
use operandi_core::shader_tree::*;
use operandi_core::*;

/// A box with face 0 tagged `Paint` and face 1 tagged `Other`.
fn tagged_box() -> (Editor, NodeId) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.active_mut().unwrap().mesh = Mesh::box_mesh(DVec3::ZERO, DVec3::ONE, 1).unwrap().into();
    e.scene.selection.mode = Mode::Polygon;
    e.synchronize_identities().unwrap();
    for (face, name) in [(0, "Paint"), (1, "Other")] {
        e.scene.selection.faces = vec![face].into();
        e.dispatch(Command::SetMaterial(MaterialAssignment {
            name: name.into(),
            expected: None,
            material: Some(Material::default()),
        }))
        .unwrap();
    }
    let group = group_of(&e, "Paint");
    (e, group)
}

fn group_of(e: &Editor, tag: &str) -> NodeId {
    e.scene
        .shader_tree
        .nodes
        .iter()
        .find(|n| matches!(&n.kind, NodeKind::Group(g) if g.tag == TagMask::Name(tag.into())))
        .unwrap_or_else(|| panic!("no group for {tag}"))
        .id
}

fn rename(e: &mut Editor, group: NodeId, name: &str) -> Result<()> {
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::RenameMaterial {
        group,
        name: name.into(),
    }))
}

fn face_tag(e: &Editor, face: usize) -> String {
    e.scene.active().unwrap().mesh.faces[face].material.clone()
}

fn layer_names(e: &Editor) -> Vec<String> {
    e.scene
        .shader_tree
        .nodes
        .iter()
        .map(|n| n.name.clone())
        .collect()
}

#[test]
fn renaming_a_material_group_renames_its_tag_everywhere() {
    let (mut e, group) = tagged_box();
    assert_eq!(e.scene.material_group_tag(group).as_deref(), Some("Paint"));
    rename(&mut e, group, " Lacquer ").unwrap();
    assert_eq!(face_tag(&e, 0), "Lacquer");
    assert_eq!(face_tag(&e, 1), "Other", "other materials stay");
    let node = e.scene.shader_tree.get(group).unwrap();
    assert_eq!(node.name, "Lacquer");
    assert!(matches!(&node.kind, NodeKind::Group(g) if g.tag == TagMask::Name("Lacquer".into())));
    let names = layer_names(&e);
    assert!(names.contains(&"Lacquer Material".to_owned()), "{names:?}");
    assert!(!names.iter().any(|n| n.contains("Paint")), "{names:?}");
    assert!(e.scene.materials.contains_key("Lacquer"));
    assert!(!e.scene.materials.contains_key("Paint"));
    let materials = &e.scene.active().unwrap().mesh.face_summary().materials;
    assert!(materials.iter().any(|m| m == "Lacquer"), "{materials:?}");
    assert!(!materials.iter().any(|m| m == "Paint"), "{materials:?}");
    assert!(e.scene.shader_tree.material_for_tag("Lacquer").is_some());
}

#[test]
fn undo_and_redo_a_material_rename() {
    let (mut e, group) = tagged_box();
    let before = e.scene.clone();
    rename(&mut e, group, "Lacquer").unwrap();
    let after = e.scene.clone();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(face_tag(&e, 0), "Paint");
    assert_eq!(e.scene.shader_tree, before.shader_tree);
    assert_eq!(e.scene.materials, before.materials);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(face_tag(&e, 0), "Lacquer");
    assert_eq!(e.scene.shader_tree, after.shader_tree);
}

#[test]
fn a_bad_material_name_is_refused_and_changes_nothing() {
    let (mut e, group) = tagged_box();
    let before = e.scene.clone();
    for name in ["", "  ", "Default", "Other"] {
        assert!(rename(&mut e, group, name).is_err(), "{name:?} was taken");
        assert_eq!(e.scene, before, "{name:?} changed the scene");
    }
}

#[test]
fn a_group_named_apart_from_its_tag_is_not_a_material_name() {
    let (mut e, group) = tagged_box();
    let mut node = e.scene.shader_tree.get(group).unwrap().clone();
    node.name = "My label".into();
    e.dispatch(Command::ShaderTree(ShaderTreeEdit::Replace {
        node,
        continuing: false,
    }))
    .unwrap();
    assert_eq!(e.scene.material_group_tag(group), None);
    assert!(rename(&mut e, group, "Lacquer").is_err());
    assert_eq!(face_tag(&e, 0), "Paint");
}
