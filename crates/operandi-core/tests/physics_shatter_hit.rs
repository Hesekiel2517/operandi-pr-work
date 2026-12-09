//! Shatter at the hit (physics stage 8c): `impact:hit` crowds the small
//! pieces where the mesh first strikes the ground in a simulation of the
//! scene, leaves the scene's own cache alone, and is refused when nothing
//! hits the mesh. Provisional (PHYS-Q18c).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn err(e: &mut Editor, text: &str) -> String {
    command_line::run_line(e, text)
        .expect("headless")
        .expect_err("should be refused")
}

fn add_box(e: &mut Editor, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

/// The pieces under the selected group: volume and world middle.
fn pieces(e: &Editor) -> Vec<(f64, DVec3)> {
    let group = e.scene.selection.item.expect("the group is selected");
    e.scene
        .items
        .iter()
        .filter(|i| i.parent == Some(group) && i.is_mesh())
        .map(|i| {
            let m = &i.mesh;
            let mut v = 0.0;
            for f in m.faces.iter() {
                let p: Vec<DVec3> = f.vertices.iter().map(|&k| m.vertices[k as usize]).collect();
                for w in 1..p.len() - 1 {
                    v += p[0].dot(p[w].cross(p[w + 1])) / 6.0;
                }
            }
            (v, i.transform.translation)
        })
        .collect()
}

#[test]
fn small_pieces_gather_where_the_cube_lands() {
    let mut e = Editor::default();
    let floor = add_box(&mut e, dvec3(0., -0.25, 0.), dvec3(10., 0.5, 10.));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{floor}"),
    );
    let cube = add_box(&mut e, dvec3(0., 2., 0.), DVec3::ONE);
    e.scene.item_mut(cube).unwrap().transform.rotation = dvec3(0.4, 0.0, 0.5);
    // Corner first: the lowest corner strikes the floor.
    let world = e.scene.world_matrix(cube).unwrap();
    let corner = e
        .scene
        .item(cube)
        .unwrap()
        .mesh
        .vertices
        .iter()
        .map(|v| world.transform_point3(*v))
        .min_by(|a, b| a.y.total_cmp(&b.y))
        .unwrap();
    ok(
        &mut e,
        &format!("operandi.physics.shatter item:{cube} pieces:40 impact:hit"),
    );
    let mut found = pieces(&e);
    found.sort_by(|a, b| a.1.distance(corner).total_cmp(&b.1.distance(corner)));
    let near: f64 = found[..10].iter().map(|p| p.0).sum();
    let far: f64 = found[found.len() - 10..].iter().map(|p| p.0).sum();
    assert!(
        near * 3.0 < far,
        "small pieces at the corner that lands: {near} / {far}"
    );
    e.physics_sync();
    assert!(
        !e.physics_ready_at(5),
        "the scene's own simulation wasn't run"
    );
}

#[test]
fn nothing_to_hit_is_refused() {
    let mut e = Editor::default();
    let cube = add_box(&mut e, dvec3(0., 2., 0.), DVec3::ONE);
    let message = err(
        &mut e,
        &format!("operandi.physics.shatter item:{cube} impact:hit"),
    );
    assert!(message.contains("Nothing hits"), "{message}");
    assert!(e.scene.item(cube).unwrap().visible, "nothing changed");
}
