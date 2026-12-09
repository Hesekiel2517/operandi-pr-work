//! An Alembic file's `N` normals come in like OBJ `vn` (#540, OI-14..20):
//! as each mesh's "Surface Normal" vertex normal map, one per corner, as
//! written, which shading uses in place of the normals worked out from the
//! shape.
//!
//! Acceptance criteria:
//! 1. Per-corner `N` normals land on the matching corners of the imported
//!    polygon, as written, in the "Surface Normal" map shading reads.
//! 2. A file without `N` gets no normal map.
//! 3. A Z-up scene turns the normals with the points: through the top
//!    item's transform since #916, the mesh keeping the file's own space.
use glam::DVec3;
use operandi_core::interchange::{self, IMPORTED_NORMAL_MAP, IoOptions};
use operandi_core::shading::{SmoothingSettings, mesh_corner_normals};
use operandi_core::*;

/// A flat quad in the XZ plane (Alembic is Y-up) whose corners lean their
/// normals outward, none of unit length.
const NORMALS: [[f32; 3]; 4] = [[-1., 2., -1.], [1., 2., -1.], [0., 5., 0.], [-1., 2., 1.]];

/// The quad written as an Alembic file, with or without its normals,
/// imported with `options`; its mesh.
fn import(name: &str, with_normals: bool, options: IoOptions) -> Mesh {
    let scene = import_scene(name, with_normals, options);
    let item = scene.items.iter().find(|i| !i.mesh.faces.is_empty());
    (*item.expect("a mesh").mesh).clone()
}

/// [`import`]'s whole scene.
fn import_scene(name: &str, with_normals: bool, options: IoOptions) -> Scene {
    let dir = std::env::temp_dir().join(format!("operandi-abc-normals-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    let quad = operandi_alembic::Mesh {
        name: "Quad".into(),
        points: vec![[0., 0., 0.], [1., 0., 0.], [1., 0., 1.], [0., 0., 1.]],
        face_counts: vec![4],
        indices: vec![0, 1, 2, 3],
        uvs: None,
        normals: with_normals.then(|| NORMALS.to_vec()),
        node: None,
    };
    operandi_alembic::write(&path, &[], &[quad]).unwrap();
    interchange::set_io_options(options);
    let imported = interchange::import(&path);
    interchange::set_io_options(IoOptions::default());
    imported.unwrap().scene
}

/// The written normal of the point the polygon's corner `c` uses, turned
/// by `turn`.
fn written_at(mesh: &Mesh, c: usize, turn: impl Fn(DVec3) -> DVec3) -> DVec3 {
    let point = mesh.vertices[mesh.faces[0].vertices[c] as usize];
    // The file's corners are its points in order, so a corner's normal
    // follows its point wherever the import put it.
    let i = [[0., 0., 0.], [1., 0., 0.], [1., 0., 1.], [0., 0., 1.]]
        .iter()
        .position(|p| turn(DVec3::from_array(*p)).distance(point) < 1e-9)
        .expect("a written point");
    turn(DVec3::from_array(NORMALS[i].map(f64::from)))
}

#[test]
fn abc_normals_come_in_as_written_in_the_surface_normal_map() {
    let mesh = import("normals.abc", true, IoOptions::default());
    assert_eq!(mesh.attributes.normal_map_order, [IMPORTED_NORMAL_MAP]);
    let corners = &mesh.attributes.corner_normals[IMPORTED_NORMAL_MAP][0];
    for (c, got) in corners.iter().enumerate() {
        let want = written_at(&mesh, c, |v| v);
        assert!(
            got.get().unwrap().distance(want) < 1e-6,
            "{got:?} vs {want}"
        );
    }
    // Shading reads them (normalised) instead of the flat quad's normal.
    let shaded = mesh_corner_normals(&mesh, &SmoothingSettings::default());
    let want = written_at(&mesh, 0, |v| v).normalize();
    assert!(shaded[0][0].distance(want) < 1e-6, "{:?}", shaded[0][0]);
}

#[test]
fn an_abc_file_without_normals_gets_no_normal_map() {
    let mesh = import("plain.abc", false, IoOptions::default());
    assert!(mesh.attributes.corner_normals.is_empty());
    assert!(mesh.attributes.normal_map_order.is_empty());
}

#[test]
fn a_z_up_scene_turns_the_abc_item_and_its_normals_with_it() {
    // Since #916 the mesh keeps the file's own space; the top item's
    // transform makes the turn, for the points and the normals alike.
    let options = IoOptions {
        up_axis: 2,
        ..IoOptions::default()
    };
    let turn = options.file_to_scene();
    let scene = import_scene("z-up.abc", true, options);
    let item = scene
        .items
        .iter()
        .find(|i| !i.mesh.faces.is_empty())
        .unwrap();
    let world = scene.world_matrix(item.id).unwrap();
    let mesh = &item.mesh;
    let corners = &mesh.attributes.corner_normals[IMPORTED_NORMAL_MAP][0];
    for (c, got) in corners.iter().enumerate() {
        let want = written_at(mesh, c, |v| v);
        assert!(
            got.get().unwrap().distance(want) < 1e-6,
            "{got:?} vs {want}"
        );
        let point = mesh.vertices[mesh.faces[0].vertices[c] as usize];
        let turned = world.transform_point3(point);
        assert!(
            turned.distance(turn * point) < 1e-9,
            "{turned} vs {}",
            turn * point
        );
        let normal = world.transform_vector3(want);
        assert!(
            normal.distance(turn * want) < 1e-9,
            "{normal} vs {}",
            turn * want
        );
    }
}

/// Two triangles with a shared edge, written directly with the vendored
/// Alembic library. This exercises layouts the Operandi writer never emits.
fn fixture_scene() -> Scene {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/alembic/normals.abc");
    interchange::import(&path).unwrap().scene
}

fn fixture_mesh<'a>(scene: &'a Scene, name: &str) -> &'a Mesh {
    &scene.items.iter().find(|i| i.name == name).unwrap().mesh
}

fn fixture_normals(scene: &Scene, name: &str) -> Vec<[f32; 3]> {
    let mesh = fixture_mesh(scene, name);
    mesh.attributes.corner_normals[IMPORTED_NORMAL_MAP]
        .iter()
        .flat_map(|row| row.iter().map(|n| n.get_f32().unwrap()))
        .collect()
}

#[test]
fn indexed_and_unindexed_scopes_assign_normals_to_the_matching_corners() {
    let scene = fixture_scene();
    let a = [1., 2., 3.];
    let b = [4., 5., 6.];
    assert_eq!(fixture_normals(&scene, "Vertex"), [a, b, b, b, a, b]);
    assert_eq!(fixture_normals(&scene, "Varying"), [b, a, b, a, a, b]);
    assert_eq!(fixture_normals(&scene, "Uniform"), [a, a, a, b, b, b]);
    assert_eq!(fixture_normals(&scene, "Seam"), [a, b, a, a, b, b]);
}

fn fixture_item<'a>(scene: &'a Scene, name: &str) -> &'a Item {
    scene.items.iter().find(|i| i.name == name).unwrap()
}

#[test]
fn a_mirrored_nonuniform_scale_stays_on_the_item_and_shades_as_before() {
    // The "Mirror" node and its one mesh are one item (#916): the mesh
    // keeps the file's points and normals, the item the mirroring scale.
    let scene = fixture_scene();
    let item = fixture_item(&scene, "Mirror");
    assert_eq!(item.transform.scale.abs(), DVec3::new(2., 4., 1.));
    let world = scene.world_matrix(item.id).unwrap();
    assert!(world.determinant() < 0., "still mirrored");
    let mesh = &item.mesh;
    assert_eq!(mesh.vertices[1], DVec3::new(1., 0., 0.));
    assert!(
        world
            .transform_point3(mesh.vertices[1])
            .distance(DVec3::new(-2., 0., 0.))
            < 1e-9
    );
    assert_eq!(fixture_normals(&scene, "Mirror"), [[2., 4., 3.]; 6]);
    // Placed by the item, the written normal turns as the baked import
    // turned it: by the inverse transpose, to (-1, 1, 3).
    let turned = world
        .inverse()
        .transpose()
        .transform_vector3(DVec3::new(2., 4., 3.));
    assert!(turned.distance(DVec3::new(-1., 1., 3.)) < 1e-9, "{turned}");
}

#[test]
fn a_flattening_transform_keeps_a_sliver_of_scale_and_the_mesh_its_normals() {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/alembic/normals.abc");
    let imported = interchange::import(&path).unwrap();
    let item = fixture_item(&imported.scene, "Flat");
    assert_eq!(item.transform.scale, DVec3::new(1., 1., 1e-6));
    assert!(
        imported
            .notes
            .iter()
            .any(|n| n.contains("flattened an axis"))
    );
    assert_eq!(fixture_normals(&imported.scene, "Flat"), [[1., 2., 3.]; 6]);
}

#[test]
fn surplus_constant_and_nonfinite_normals_leave_the_geometry_usable() {
    let scene = fixture_scene();
    for name in ["SurplusConstant", "Nonfinite"] {
        let mesh = fixture_mesh(&scene, name);
        assert_eq!(mesh.faces.len(), 2);
        assert!(mesh.attributes.normal_map_order.is_empty());
        assert!(mesh.attributes.corner_normals.is_empty());
    }
}

#[test]
fn imported_normal_seams_survive_undo_redo_and_native_save() {
    let scene = fixture_scene();
    let normals = fixture_normals(&scene, "Seam");
    let mut editor = Editor::default();
    let before = editor.scene.items.clone();
    editor
        .dispatch(Command::ImportScene {
            scene: Box::new(scene),
        })
        .unwrap();
    assert_eq!(fixture_normals(&editor.scene, "Seam"), normals);
    editor.dispatch(Command::Undo).unwrap();
    assert_eq!(editor.scene.items, before);
    editor.dispatch(Command::Redo).unwrap();
    assert_eq!(fixture_normals(&editor.scene, "Seam"), normals);
    let dir = std::env::temp_dir().join(format!("operandi-abc-reopen-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("normals.opscene");
    persistence::save(&path, &editor.scene).unwrap();
    assert_eq!(persistence::load(&path).unwrap(), editor.scene);
    std::fs::remove_dir_all(dir).unwrap();
}
