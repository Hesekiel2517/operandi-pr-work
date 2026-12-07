//! Shatter (physics stage 8, fracture): a closed mesh breaks into closed
//! Voronoi pieces that fill it, glued where they share a face; the same
//! seed gives the same pieces; the impact pattern crowds small pieces at
//! the impact; bad input is refused; one undo step. With the solver, a
//! glued cube that lands hard comes apart and one with unbreakable glue
//! doesn't. Names and defaults are provisional (PHYS-Q18).
use glam::{DVec3, dvec3};
use operandi_core::physics_items::PhysicsData;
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

fn add_box(e: &mut Editor, name: &str, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

/// The pieces (children of the selected group that are meshes), with each
/// one's volume and world middle.
fn pieces(e: &Editor) -> Vec<(u64, f64, DVec3)> {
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
            (i.id, v, i.transform.translation)
        })
        .collect()
}

fn bonds(e: &Editor) -> usize {
    e.scene
        .items
        .iter()
        .filter(|i| {
            matches!(
                i.common.physics.as_deref(),
                Some(PhysicsData::Constraint(_))
            )
        })
        .count()
}

#[test]
fn a_cube_breaks_into_closed_glued_pieces_that_fill_it() {
    let mut e = Editor::default();
    let cube = add_box(&mut e, "Block", dvec3(0., 1., 0.), DVec3::ONE);
    ok(
        &mut e,
        &format!("operandi.physics.shatter item:{cube} pieces:12"),
    );
    let found = pieces(&e);
    assert_eq!(found.len(), 12, "a convex mesh: one piece per seed");
    let total: f64 = found.iter().map(|p| p.1).sum();
    assert!((total - 1.0).abs() < 1e-6, "they fill the cube: {total}");
    for (id, v, centre) in &found {
        let item = e.scene.item(*id).unwrap();
        assert!(*v > 0.0, "every piece holds a volume");
        assert!(item.mesh.validate().is_ok(), "every piece is a sound mesh");
        assert!(item.physics_body().is_some(), "every piece is a body");
        assert!((centre.y - 1.0).abs() <= 0.5, "inside the cube: {centre}");
    }
    let n = bonds(&e);
    assert!(n >= 11, "neighbours are glued (a connected cube): {n}");
    assert!(!e.scene.item(cube).unwrap().visible, "the source is hidden");
    let inside = e
        .scene
        .items
        .iter()
        .filter(|i| i.parent.is_some())
        .flat_map(|i| {
            i.mesh
                .faces
                .iter()
                .map(|f| f.material.clone())
                .collect::<Vec<_>>()
        })
        .filter(|m| m == physics_shatter::INSIDE_MATERIAL)
        .count();
    assert!(inside > 0, "cut faces get the inside material");

    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(cube).unwrap().visible);
    assert_eq!(bonds(&e), 0);
    assert_eq!(e.scene.items.iter().filter(|i| i.is_mesh()).count(), 1);
}

#[test]
fn the_same_seed_gives_the_same_pieces() {
    let run = |seed: u32| {
        let mut e = Editor::default();
        let cube = add_box(&mut e, "Block", DVec3::ZERO, DVec3::ONE);
        ok(
            &mut e,
            &format!("operandi.physics.shatter item:{cube} pieces:8 seed:{seed}"),
        );
        pieces(&e).into_iter().map(|p| p.2).collect::<Vec<_>>()
    };
    assert_eq!(run(3), run(3));
    assert_ne!(run(3), run(4));
}

#[test]
fn the_impact_pattern_crowds_small_pieces_at_the_impact() {
    let mut e = Editor::default();
    let cube = add_box(&mut e, "Block", DVec3::ZERO, DVec3::splat(2.0));
    ok(
        &mut e,
        &format!("operandi.physics.shatter item:{cube} pieces:40 pattern:impact impact:[1,0,0]"),
    );
    let mut found = pieces(&e);
    found.sort_by(|a, b| {
        a.2.distance(dvec3(1., 0., 0.))
            .total_cmp(&b.2.distance(dvec3(1., 0., 0.)))
    });
    let near: f64 = found[..10].iter().map(|p| p.1).sum();
    let far: f64 = found[found.len() - 10..].iter().map(|p| p.1).sum();
    assert!(near * 3.0 < far, "small near the impact: {near} / {far}");
}

#[test]
fn bad_shatters_are_refused() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let plane = e.scene.active().unwrap().id;
    e.scene.active_mut().unwrap().mesh = Mesh {
        vertices: vec![
            dvec3(0., 0., 0.),
            dvec3(1., 0., 0.),
            dvec3(1., 0., 1.),
            dvec3(0., 0., 1.),
        ],
        faces: vec![Face {
            vertices: vec![0, 1, 2, 3],
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        }]
        .into(),
        ..Default::default()
    }
    .into();
    assert!(err(&mut e, &format!("operandi.physics.shatter item:{plane}")).contains("closed"));
    let cube = add_box(&mut e, "Block", DVec3::ZERO, DVec3::ONE);
    for bad in ["pieces:1", "pieces:9999", "pattern:star", "breakForce:-1"] {
        err(
            &mut e,
            &format!("operandi.physics.shatter item:{cube} {bad}"),
        );
    }
    assert_eq!(bonds(&e), 0, "nothing changed");
}

#[cfg(feature = "physics")]
fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

/// The largest distance between two piece middles at frame 36, in the
/// shown scene, after dropping a shattered cube from 3 m.
#[cfg(feature = "physics")]
fn spread_after_landing(break_force: &str) -> f64 {
    let mut e = Editor::default();
    let floor = add_box(&mut e, "Floor", dvec3(0., -0.25, 0.), dvec3(10., 0.5, 10.));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{floor}"),
    );
    let cube = add_box(&mut e, "Block", dvec3(0., 3., 0.), DVec3::ONE);
    ok(
        &mut e,
        &format!("operandi.physics.shatter item:{cube} pieces:10 breakForce:{break_force}"),
    );
    let ids: Vec<u64> = pieces(&e).into_iter().map(|p| p.0).collect();
    ok(&mut e, "operandi.physics.simulate frame:36");
    go_to(&mut e, 36);
    let shown = e.evaluated(operandi_core::evaluate::Purpose::Final);
    let at: Vec<DVec3> = ids
        .iter()
        .map(|&id| shown.world_matrix(id).unwrap().w_axis.truncate())
        .collect();
    let mut most = 0.0f64;
    for a in &at {
        for b in &at {
            most = most.max(a.distance(*b));
        }
    }
    most
}

#[cfg(feature = "physics")]
#[test]
fn weak_glue_breaks_on_landing_and_strong_glue_holds() {
    let held = spread_after_landing("none");
    let broken = spread_after_landing("1");
    assert!(held < 1.8, "unbreakable glue keeps the cube whole: {held}");
    assert!(
        broken > held + 0.3,
        "weak glue lets it come apart: {broken} / {held}"
    );
}
