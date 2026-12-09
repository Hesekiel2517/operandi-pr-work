//! Alembic import keeps the file's transform hierarchy (#916).
//!
//! Acceptance criteria:
//! 1. Transform nodes come in as items under their parents; one holding
//!    nothing (a null or locator) is a Group Locator.
//! 2. A node holding exactly one mesh and no other node (`part` →
//!    `part_Shape`) is one mesh item named after the node.
//! 3. A node holding several meshes is a Group Locator with a mesh item
//!    for each; a mesh at the top is a top-level mesh item.
//! 4. Each item keeps its own transform and each mesh its own points, so
//!    a part turns about its group's pivot and lands where the file put it.
//! 5. Only the top items turn to a Z-up scene.
//! 6. Importing is one undo step, and the scene saves and reopens as it is.
use glam::{DMat4, DVec3};
use operandi_alembic::{Mesh as AbcMesh, Node};
use operandi_core::interchange::{self, IoOptions};
use operandi_core::*;

fn node(name: &str, parent: Option<usize>, at: DVec3) -> Node {
    Node {
        name: name.into(),
        parent,
        matrix: DMat4::from_translation(at).to_cols_array(),
    }
}

/// A triangle with points around `at`, held by `node`.
fn triangle(name: &str, node: Option<usize>, at: DVec3) -> AbcMesh {
    let p = |x: f64, z: f64| (at + DVec3::new(x, 0., z)).to_array();
    AbcMesh {
        name: name.into(),
        points: vec![p(0., 0.), p(1., 0.), p(0., 1.)],
        face_counts: vec![3],
        indices: vec![0, 1, 2],
        node,
        ..Default::default()
    }
}

/// A car: a door turning about its hinge group, an empty marker, a group
/// of two loose parts, and one mesh at the top.
fn car(path: &std::path::Path) {
    let hinge = DVec3::new(0.5, 1., 0.);
    let nodes = [
        node("Car", None, DVec3::new(1., 0., 0.)),
        node("Door_grp", Some(0), hinge),
        node("Door", Some(1), -hinge),
        node("Marker", Some(0), DVec3::new(0., 2., 0.)),
        node("Parts", Some(0), DVec3::ZERO),
    ];
    let meshes = [
        triangle("Door_Shape", Some(2), hinge),
        triangle("Bolt", Some(4), DVec3::ZERO),
        triangle("Nut", Some(4), DVec3::Z),
        triangle("Loose", None, DVec3::ZERO),
    ];
    operandi_alembic::write(path, &nodes, &meshes).unwrap();
}

fn import(name: &str, options: IoOptions) -> Scene {
    let dir = std::env::temp_dir().join(format!("operandi-abc-tree-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    car(&path);
    interchange::set_io_options(options);
    let imported = interchange::import(&path);
    interchange::set_io_options(IoOptions::default());
    imported.unwrap().scene
}

fn item<'a>(scene: &'a Scene, name: &str) -> &'a Item {
    let mut found = scene.items.iter().filter(|i| i.name == name);
    let item = found.next().unwrap_or_else(|| panic!("no item {name}"));
    assert!(found.next().is_none(), "one item named {name}");
    item
}

fn parent_name(scene: &Scene, name: &str) -> Option<String> {
    let parent = item(scene, name).parent?;
    Some(scene.items.iter().find(|i| i.id == parent)?.name.clone())
}

#[test]
fn the_node_tree_comes_in_with_nulls_as_group_locators() {
    let scene = import("tree.abc", IoOptions::default());
    for (name, parent) in [
        ("Car", None),
        ("Door_grp", Some("Car")),
        ("Door", Some("Door_grp")),
        ("Marker", Some("Car")),
        ("Parts", Some("Car")),
        ("Bolt", Some("Parts")),
        ("Nut", Some("Parts")),
        ("Loose", None),
    ] {
        assert_eq!(
            parent_name(&scene, name).as_deref(),
            parent,
            "{name}'s parent"
        );
    }
    for name in ["Car", "Door_grp", "Marker", "Parts"] {
        assert!(
            item(&scene, name).is_group_locator(),
            "{name} is a Group Locator"
        );
    }
    for name in ["Door", "Bolt", "Nut", "Loose"] {
        assert_eq!(item(&scene, name).mesh.faces.len(), 1, "{name} is a mesh");
    }
    assert!(
        scene.items.iter().all(|i| i.name != "Door_Shape"),
        "the shape is merged into its node"
    );
    assert_eq!(scene.items.len(), 8);
}

#[test]
fn a_part_keeps_its_own_space_and_turns_about_its_group_s_pivot() {
    let mut scene = import("pivot.abc", IoOptions::default());
    let hinge = DVec3::new(0.5, 1., 0.);
    let door = item(&scene, "Door");
    // The mesh keeps the file's points; the items place it.
    assert_eq!(door.mesh.vertices[0], hinge);
    assert_eq!(item(&scene, "Door_grp").transform.translation, hinge);
    let world = scene.world_matrix(door.id).unwrap();
    assert!(
        world
            .transform_point3(door.mesh.vertices[0])
            .distance(DVec3::new(1., 0., 0.) + hinge)
            < 1e-9,
        "where the file put it"
    );
    // Turning the hinge group leaves the hinge where it is.
    let group = item(&scene, "Door_grp").id;
    scene.item_mut(group).unwrap().transform.rotation.y = std::f64::consts::FRAC_PI_2;
    let door = item(&scene, "Door");
    let world = scene.world_matrix(door.id).unwrap();
    let on_hinge = world.transform_point3(door.mesh.vertices[0]);
    assert!(
        on_hinge.distance(DVec3::new(1., 0., 0.) + hinge) < 1e-9,
        "{on_hinge}"
    );
}

#[test]
fn only_the_top_items_turn_to_a_z_up_scene() {
    let options = IoOptions {
        up_axis: 2,
        ..IoOptions::default()
    };
    let turn = options.file_to_scene();
    let scene = import("z-up.abc", options);
    let marker = scene.world_matrix(item(&scene, "Marker").id).unwrap();
    let want = turn * DVec3::new(1., 2., 0.);
    assert!(marker.transform_point3(DVec3::ZERO).distance(want) < 1e-9);
    // Below the top, the file's own transforms as they were.
    assert_eq!(
        item(&scene, "Marker").transform.translation,
        DVec3::new(0., 2., 0.)
    );
    let loose = scene.world_matrix(item(&scene, "Loose").id).unwrap();
    assert!(loose.transform_vector3(DVec3::Y).distance(turn * DVec3::Y) < 1e-9);
}

#[test]
fn importing_the_tree_is_one_undo_step_and_survives_save_and_reopen() {
    let scene = import("undo.abc", IoOptions::default());
    let mut editor = Editor::default();
    let before = editor.scene.items.clone();
    editor
        .dispatch(Command::ImportScene {
            scene: Box::new(scene),
        })
        .unwrap();
    let after = editor.scene.items.clone();
    assert!(after.len() > before.len());
    editor.dispatch(Command::Undo).unwrap();
    assert_eq!(editor.scene.items, before);
    editor.dispatch(Command::Redo).unwrap();
    assert_eq!(editor.scene.items, after);
    let dir = std::env::temp_dir().join(format!("operandi-abc-tree-save-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("tree.opscene");
    persistence::save(&path, &editor.scene).unwrap();
    assert_eq!(persistence::load(&path).unwrap(), editor.scene);
    std::fs::remove_dir_all(dir).unwrap();
}
