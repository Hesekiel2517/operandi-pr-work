//! Shatter keeps face data (review of #862): a piece's outside triangles
//! keep their source polygon's smoothing, part tag and UVs (each UV map
//! read where the triangle's corners sit on the source), and its cut faces
//! get the inside material with no UVs. Levels keep it too.
use glam::{DVec2, DVec3};
use operandi_core::*;

const MAP: &str = "Texture";

/// A 2 m smoothed, part-tagged cube whose UV map is its points' x and y.
fn mapped_cube() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    let mut mesh = cube_geometry(DVec3::ZERO, DVec3::splat(2.0)).unwrap();
    let corners: Vec<Vec<Option<DVec2>>> = mesh
        .faces
        .iter()
        .map(|f| {
            (f.vertices.iter())
                .map(|&v| Some(mesh.vertices[v as usize].truncate()))
                .collect()
        })
        .collect();
    let mut faces = mesh.faces.to_vec();
    for f in &mut faces {
        f.smooth = true;
        f.part = Some("Shell".into());
    }
    mesh.faces = faces.into();
    let mut maps = std::collections::BTreeMap::new();
    maps.insert(MAP.to_string(), corners);
    mesh.uv_maps = maps.into();
    item.mesh = mesh.into();
    e
}

/// Checks every piece; returns how many outside and cut triangles it saw.
fn check_pieces(e: &Editor) -> (usize, usize) {
    let (mut outside, mut cut) = (0, 0);
    for item in e.scene.items.iter().filter(|i| i.physics_body().is_some()) {
        let world = e.scene.world_matrix(item.id).unwrap();
        let m = &item.mesh;
        let map = &m.uv_maps[MAP];
        for (f, face) in m.faces.iter().enumerate() {
            if face.material == physics_shatter::INSIDE_MATERIAL {
                cut += 1;
                assert!(!face.smooth && face.part.is_none());
                assert!(map[f].iter().all(Option::is_none), "a cut has no UVs");
                continue;
            }
            outside += 1;
            assert!(face.smooth, "smoothing kept");
            assert_eq!(face.part.as_deref(), Some("Shell"));
            for (k, &v) in face.vertices.iter().enumerate() {
                let p = world.transform_point3(m.vertices[v as usize]);
                let uv = map[f][k].expect("an outside corner has a UV");
                assert!(uv.distance(p.truncate()) < 1e-6, "{uv} at {p}");
            }
        }
    }
    (outside, cut)
}

#[test]
fn pieces_keep_uvs_smoothing_and_part() {
    let mut e = mapped_cube();
    let line = "operandi.physics.shatter pieces:8 seed:3";
    if let Err(err) = command_line::run_line(&mut e, line).expect("headless") {
        panic!("{err}");
    }
    let (outside, cut) = check_pieces(&e);
    assert!(outside > 8 && cut > 8, "{outside} outside, {cut} cut");
}

#[test]
fn broken_again_pieces_keep_them_too() {
    let mut e = mapped_cube();
    let line = "operandi.physics.shatter pieces:4 seed:3 levels:2 subPieces:3";
    if let Err(err) = command_line::run_line(&mut e, line).expect("headless") {
        panic!("{err}");
    }
    let (outside, cut) = check_pieces(&e);
    assert!(outside > 8 && cut > 8, "{outside} outside, {cut} cut");
}
