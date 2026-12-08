//! #540, OI-14..20: an OBJ file's normals (`vn`) always come in, as each
//! mesh's "Surface Normal" vertex normal map, which shading uses in place
//! of the normals worked out from the shape, unless Import Normals is off
//! (Jason 2026-12-06, an Operandi-only option for testing problems).
//!
//! Acceptance criteria:
//! 1. `f v/vt/vn` and `f v//vn` corners get the file's normals, exactly as
//!    written (not normalised), in a map named "Surface Normal" that
//!    shading reads.
//! 2. A polygon with some corners naming a normal keeps those; its other
//!    corners, and polygons naming none, are shaded from the shape.
//! 3. A file without `vn`, or whose `vn` lines no polygon uses, gets no
//!    normal map.
//! 4. A Z-up scene turns the normals with the points.
//! 5. A normal index past the file's normals is refused with its line.
//! 6. Import Normals off: no normal map, shading from the shape, and the
//!    same polygons, points and UVs as with it on; a bad normal index is
//!    still refused (the file reads or fails the same either way).
use glam::DVec3;
use operandi_core::interchange::{self, IMPORTED_NORMAL_MAP, IoOptions};
use operandi_core::shading::{SmoothingSettings, mesh_corner_normals};
use operandi_core::*;

/// `text` imported as an OBJ file with `options`; its first mesh.
fn import(name: &str, text: &str, options: IoOptions) -> Result<Mesh> {
    let dir = std::env::temp_dir().join(format!("operandi-obj-normals-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    interchange::set_io_options(options);
    let imported = interchange::import(&path);
    interchange::set_io_options(IoOptions::default());
    let scene = imported?.scene;
    let item = scene.items.iter().find(|i| !i.mesh.faces.is_empty());
    Ok((*item.expect("a mesh").mesh).clone())
}

/// A flat quad in the XY plane whose corners lean their normals outward
/// (none of unit length), a triangle with normals on two corners of
/// three, and a triangle with none.
const LEANING: &str = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nv 2 0 0\n\
    vt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\n\
    vn -1 -1 2\nvn 1 -1 2\nvn 0 0 5\nvn -1 1 2\n\
    f 1/1/1 2/2/2 3/3/3 4/4/4\nf 2//2 5 3//3\nf 2 5 3\n";

fn corners(mesh: &Mesh, f: usize) -> Vec<Option<DVec3>> {
    mesh.attributes.corner_normals[IMPORTED_NORMAL_MAP][f].to_options()
}

fn close(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < 1e-9
}

#[test]
fn obj_normals_come_in_as_written_in_the_surface_normal_map() {
    let mesh = import("leaning.obj", LEANING, IoOptions::default()).unwrap();
    assert_eq!(IMPORTED_NORMAL_MAP, "Surface Normal");
    assert_eq!(mesh.attributes.normal_map_order, [IMPORTED_NORMAL_MAP]);
    let quad = corners(&mesh, 0);
    let written = [(-1., -1., 2.), (1., -1., 2.), (0., 0., 5.), (-1., 1., 2.)]
        .map(|(x, y, z)| DVec3::new(x, y, z));
    for (got, want) in quad.iter().zip(written) {
        assert!(close(got.unwrap(), want), "{got:?} vs {want}");
    }
    // Shading takes the file's normals (made unit length as it reads
    // them), not the flat quad's +Z.
    let shaded = mesh_corner_normals(&mesh, &SmoothingSettings::default());
    assert!(close(shaded[0][0], written[0].normalize()));
}

#[test]
fn corners_without_a_normal_are_left_to_shading() {
    let mesh = import("partial.obj", LEANING, IoOptions::default()).unwrap();
    let partial = corners(&mesh, 1);
    assert!(close(partial[0].unwrap(), DVec3::new(1., -1., 2.)));
    assert_eq!(partial[1], None);
    assert!(close(partial[2].unwrap(), DVec3::new(0., 0., 5.)));
    assert!(corners(&mesh, 2).iter().all(Option::is_none));
    let shaded = mesh_corner_normals(&mesh, &SmoothingSettings::default());
    assert!(close(shaded[2][0], DVec3::Z), "{:?}", shaded[2][0]);
    assert!(close(shaded[1][1], DVec3::Z), "{:?}", shaded[1][1]);
}

#[test]
fn a_file_without_used_normals_gets_no_normal_map() {
    let plain = "v 0 0 0\nv 1 0 0\nv 1 1 0\nf 1 2 3\n";
    let unused = "v 0 0 0\nv 1 0 0\nv 1 1 0\nvn 0 0 1\nf 1 2 3\n";
    for (name, text) in [("plain.obj", plain), ("unused.obj", unused)] {
        let mesh = import(name, text, IoOptions::default()).unwrap();
        assert!(mesh.attributes.corner_normals.is_empty(), "{name}");
        assert!(mesh.attributes.normal_map_order.is_empty(), "{name}");
    }
}

#[test]
fn a_z_up_scene_turns_the_normals_with_the_points() {
    let text = "v 0 0 0\nv 1 0 0\nv 1 0 -1\nvn 0 2 0\nf 1//1 2//1 3//1\n";
    let options = IoOptions {
        up_axis: 2,
        ..Default::default()
    };
    let mesh = import("zup.obj", text, options).unwrap();
    // The file's up (Y) is the scene's up (Z); the length stays as written.
    assert!(
        corners(&mesh, 0)
            .iter()
            .all(|n| close(n.unwrap(), 2.0 * DVec3::Z))
    );
}

#[test]
fn a_normal_index_past_the_file_s_normals_is_refused() {
    let text = "v 0 0 0\nv 1 0 0\nv 1 1 0\nvn 0 0 1\nf 1//1 2//1 3//2\n";
    let err = import("bad.obj", text, IoOptions::default()).unwrap_err();
    assert!(
        err.contains("line 5") && err.contains("out of range"),
        "{err}"
    );
}

/// The reader keeps the file's normals as one flat list, a normal per
/// corner as written, and each mesh's rows are cut from it afterwards. A
/// corner that repeats its point, a polygon skipped for having too few
/// corners and a second object must not shift a later polygon's normals.
#[test]
fn repeated_corners_skipped_polygons_and_objects_keep_normals_in_step() {
    let text = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\n\
        vn 1 0 0\nvn 2 0 0\nvn 3 0 0\nvn 4 0 0\nvn 5 0 0\n\
        o first\n\
        f 1//1 2//2 2//5 3//3 1//5\n\
        f 1//5 2//5\n\
        f 1//4 3//3 4//2\n\
        o second\n\
        f 2//3 3//1 4//4\n";
    let dir = std::env::temp_dir().join(format!("operandi-obj-normals-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("in-step.obj");
    std::fs::write(&path, text).unwrap();
    let scene = interchange::import(&path).unwrap().scene;
    let meshes: Vec<&Mesh> = scene
        .items
        .iter()
        .filter(|i| !i.mesh.faces.is_empty())
        .map(|i| &*i.mesh)
        .collect();
    let xs = |mesh: &Mesh, f: usize| -> Vec<f64> {
        corners(mesh, f).iter().map(|n| n.unwrap().x).collect()
    };
    let [first, second] = meshes[..] else {
        panic!("two meshes, got {}", meshes.len());
    };
    // The doubled corner and the closing repeat go, with their normals;
    // the two-corner polygon is skipped, with its two.
    assert_eq!(first.faces.len(), 2);
    assert_eq!(xs(first, 0), [1., 2., 3.]);
    assert_eq!(xs(first, 1), [4., 3., 2.]);
    assert_eq!(xs(second, 0), [3., 1., 4.]);
}

#[test]
fn import_normals_off_skips_them_and_shades_from_the_shape() {
    let off = IoOptions {
        obj_import_normals: false,
        ..Default::default()
    };
    let on = import("on.obj", LEANING, IoOptions::default()).unwrap();
    let mesh = import("off.obj", LEANING, off.clone()).unwrap();
    assert!(mesh.attributes.corner_normals.is_empty());
    assert!(mesh.attributes.normal_map_order.is_empty());
    assert_eq!(mesh.vertices, on.vertices);
    assert_eq!(mesh.faces, on.faces);
    assert_eq!(mesh.uv_maps, on.uv_maps);
    // The flat quad now shades flat (+Z), not with the leaning normals.
    let shaded = mesh_corner_normals(&mesh, &SmoothingSettings::default());
    assert!(close(shaded[0][0], DVec3::Z), "{:?}", shaded[0][0]);
    let bad = "v 0 0 0\nv 1 0 0\nv 1 1 0\nvn 0 0 1\nf 1//1 2//1 3//2\n";
    let error = import("bad-off.obj", bad, off).unwrap_err();
    assert!(error.contains("OBJ line 5"), "{error}");
}
