//! An Alembic file's `N` normals come in like OBJ `vn` (#540, OI-14..20):
//! as each mesh's "Surface Normal" vertex normal map, one per corner, as
//! written, which shading uses in place of the normals worked out from the
//! shape.
//!
//! Acceptance criteria:
//! 1. Per-corner `N` normals land on the matching corners of the imported
//!    polygon, as written, in the "Surface Normal" map shading reads.
//! 2. A file without `N` gets no normal map.
//! 3. A Z-up scene turns the normals with the points.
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
    };
    operandi_alembic::write(&path, &[quad]).unwrap();
    interchange::set_io_options(options);
    let imported = interchange::import(&path);
    interchange::set_io_options(IoOptions::default());
    let scene = imported.unwrap().scene;
    let item = scene.items.iter().find(|i| !i.mesh.faces.is_empty());
    (*item.expect("a mesh").mesh).clone()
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
fn a_z_up_scene_turns_the_abc_normals_with_the_points() {
    let options = IoOptions {
        up_axis: 2,
        ..IoOptions::default()
    };
    let turn = options.file_to_scene();
    let mesh = import("z-up.abc", true, options);
    let corners = &mesh.attributes.corner_normals[IMPORTED_NORMAL_MAP][0];
    for (c, got) in corners.iter().enumerate() {
        let want = written_at(&mesh, c, |v| turn * v);
        assert!(
            got.get().unwrap().distance(want) < 1e-6,
            "{got:?} vs {want}"
        );
    }
}
