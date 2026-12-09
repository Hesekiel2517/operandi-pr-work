//! Breaks on Impact (physics stage 8d): a whole mesh body flies as one
//! and breaks into pieces where it hits, with no Shatter beforehand and no
//! items added. A Break Force it never reaches keeps it whole. Saves as
//! version 110. Provisional (PHYS-Q18d).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn add_box(e: &mut Editor, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

/// A breaking 1 m cube dropped from 3 m onto a floor, with `force` as its
/// Break Force; the editor and the cube.
fn dropped(force: f64) -> (Editor, u64) {
    let mut e = Editor::default();
    let floor = add_box(&mut e, dvec3(0., -0.25, 0.), dvec3(20., 0.5, 20.));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{floor}"),
    );
    let cube = add_box(&mut e, dvec3(0., 3., 0.), DVec3::ONE);
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{cube}"));
    for (attr, value) in [
        ("breaks", "on".to_string()),
        ("breakForce", force.to_string()),
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.set item:{cube} attr:{attr} value:{value}"),
        );
    }
    (e, cube)
}

/// The cube as shown at `frame`: its point count and its world size.
fn shown_at(e: &mut Editor, cube: u64, frame: i64) -> (usize, DVec3) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
    let shown = e.evaluated(Purpose::Final);
    let item = shown.item(cube).unwrap();
    let world = shown.world_matrix(cube).unwrap();
    let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    for p in &item.mesh.vertices {
        let w = world.transform_point3(*p);
        lo = lo.min(w);
        hi = hi.max(w);
    }
    (item.mesh.vertices.len(), hi - lo)
}

#[test]
fn a_whole_mesh_breaks_where_it_lands() {
    let (mut e, cube) = dropped(500.0);
    ok(&mut e, "operandi.physics.simulate frame:90");
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    let problems = e.physics_problems(solver);
    assert!(problems.is_empty(), "{problems:?}");
    let (points, size) = shown_at(&mut e, cube, 90);
    assert!(points > 8, "it shows as pieces: {points} points");
    assert!(
        size.x.max(size.z) > 1.3,
        "the pieces fly apart on the floor: {size}"
    );
    // Only the pieces were simulated: the scene has no new items.
    assert_eq!(e.scene.items.iter().filter(|i| i.is_mesh()).count(), 2);
}

#[test]
fn a_break_force_it_never_reaches_keeps_it_whole() {
    let (mut e, cube) = dropped(1.0e9);
    ok(&mut e, "operandi.physics.simulate frame:90");
    let (points, size) = shown_at(&mut e, cube, 90);
    assert_eq!(points, 8, "it still shows as the whole mesh");
    assert!(
        (size - DVec3::ONE).abs().max_element() < 0.05,
        "the pieces stay together as the cube: {size}"
    );
}

#[test]
fn at_the_start_frame_it_is_the_mesh_itself() {
    let (mut e, cube) = dropped(500.0);
    ok(&mut e, "operandi.physics.simulate frame:10");
    let start = e.scene.time.rate.frame_at(e.scene.time.start);
    let (points, size) = shown_at(&mut e, cube, start);
    assert_eq!(points, 8);
    assert!((size - DVec3::ONE).abs().max_element() < 1e-9);
}

#[test]
fn breaks_on_impact_saves_as_version_110_and_undoes() {
    let (mut e, cube) = dropped(800.0);
    ok(
        &mut e,
        &format!("operandi.physics.set item:{cube} attr:breakPieces value:12"),
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 110);
    let back = persistence::decode(&bytes).unwrap();
    let body = back.item(cube).unwrap().physics_body().unwrap().clone();
    assert!(body.breaks);
    assert_eq!((body.break_pieces, body.break_force), (12, 800.0));
    let bad = command_line::run_line(
        &mut e,
        &format!("operandi.physics.set item:{cube} attr:breakPieces value:1"),
    )
    .expect("headless");
    assert!(bad.is_err(), "one piece is refused");
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert!(!e.scene.item(cube).unwrap().physics_body().unwrap().breaks);
}

#[test]
fn a_kinematic_body_doesnt_break() {
    let (mut e, cube) = dropped(500.0);
    ok(
        &mut e,
        &format!("operandi.physics.set item:{cube} attr:type value:kinematic"),
    );
    ok(&mut e, "operandi.physics.simulate frame:5");
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    let problems = e.physics_problems(solver);
    assert!(
        problems.iter().any(|p| p.contains("Dynamic")),
        "{problems:?}"
    );
}

#[test]
fn it_flies_whole_until_it_hits() {
    let (mut e, cube) = dropped(500.0);
    ok(&mut e, "operandi.physics.simulate frame:40");
    for frame in [1, 5, 10, 15] {
        let (points, size) = shown_at(&mut e, cube, frame);
        assert_eq!(points, 8, "frame {frame}: the cube itself, not its pieces");
        assert!((size - DVec3::ONE).abs().max_element() < 1e-6, "{size}");
    }
    let (points, _) = shown_at(&mut e, cube, 40);
    assert!(points > 8, "broken after the hit");
}

#[test]
fn the_small_pieces_are_where_it_lands() {
    // A cube tipped onto one corner lands on that corner.
    let (mut e, cube) = dropped(500.0);
    e.scene.item_mut(cube).unwrap().transform.rotation = dvec3(0.6, 0.0, 0.785);
    ok(&mut e, "operandi.physics.simulate frame:10");
    shown_at(&mut e, cube, 10);
    let lowest = {
        let world = e.scene.world_matrix(cube).unwrap();
        let item = e.scene.item(cube).unwrap();
        item.mesh
            .vertices
            .iter()
            .map(|p| world.transform_point3(*p))
            .min_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap()
    };
    let broken = e.scene.breakable_pieces.get(cube).expect("cut").clone();
    // Each piece's size and how far its middle is from the corner it lands on.
    let mut pieces: Vec<(f64, f64)> = broken
        .pieces
        .iter()
        .zip(&broken.middles)
        .map(|((_, range), middle)| {
            let points = &broken.mesh.vertices[range.clone()];
            let (lo, hi) = points
                .iter()
                .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
                    (lo.min(*p), hi.max(*p))
                });
            (middle.distance(lowest), (hi - lo).length())
        })
        .collect();
    pieces.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mean = |s: &[(f64, f64)]| s.iter().map(|p| p.1).sum::<f64>() / s.len() as f64;
    let third = (pieces.len() / 3).max(1);
    let near = mean(&pieces[..third]);
    let far = mean(&pieces[pieces.len() - third..]);
    assert!(near < far * 0.8, "small near the hit: {near} vs {far}");
}
