//! Crumbs (physics stage 8c): Shatter's `crumbs` adds a Particles item
//! with a Bond Breaks emitter; bonds that crack on landing throw off
//! grains that stay with the pieces, nothing is thrown before anything
//! breaks, and the scene saves as version 105. Provisional (PHYS-Q18c).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::physics_items::PhysicsData;
use operandi_core::physics_particles::EmitterShape;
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

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

/// A two-level cube with crumbs, dropped corner first from 3 m onto a
/// floor; returns the editor and the crumbs' Particles item.
fn dropped() -> (Editor, u64) {
    let mut e = Editor::default();
    let floor = add_box(&mut e, dvec3(0., -0.25, 0.), dvec3(10., 0.5, 10.));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{floor}"),
    );
    let cube = add_box(&mut e, dvec3(0., 3., 0.), DVec3::ONE);
    e.scene.item_mut(cube).unwrap().transform.rotation = dvec3(0.4, 0.0, 0.5);
    ok(
        &mut e,
        &format!(
            "operandi.physics.shatter item:{cube} pieces:6 levels:2 subPieces:3 breakForce:30000 crumbs:10"
        ),
    );
    let crumbs = e
        .scene
        .items
        .iter()
        .find(|i| i.is_particles())
        .expect("a Particles item for the crumbs")
        .id;
    (e, crumbs)
}

#[test]
fn shatter_adds_crumbs_fed_by_breaking_bonds() {
    let (e, crumbs) = dropped();
    let group = e.scene.item(crumbs).unwrap().parent;
    assert!(group.is_some(), "the crumbs live with the pieces");
    let emitter = e
        .scene
        .items
        .iter()
        .find_map(|i| match i.common.physics.as_deref() {
            Some(PhysicsData::Emitter(em)) => Some(em.clone()),
            _ => None,
        })
        .expect("an emitter");
    assert_eq!(emitter.shape, EmitterShape::Breaks);
    assert_eq!(emitter.system, Some(crumbs));
    assert_eq!(emitter.rate, 10.0);
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 105);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.items.len(), e.scene.items.len());
}

#[test]
fn cracking_bonds_throw_crumbs_that_stay_with_the_pieces() {
    let (mut e, crumbs) = dropped();
    ok(&mut e, "operandi.physics.simulate frame:40");
    let count_at = |e: &mut Editor, frame: i64| {
        go_to(e, frame);
        let shown = e.evaluated(Purpose::Final);
        let world = shown.world_matrix(crumbs).unwrap();
        shown
            .item(crumbs)
            .unwrap()
            .mesh
            .vertices
            .iter()
            .map(|v| world.transform_point3(*v))
            .collect::<Vec<_>>()
    };
    assert!(
        count_at(&mut e, 10).is_empty(),
        "nothing before the landing"
    );
    let grains = count_at(&mut e, 40);
    assert!(
        grains.len() >= 10,
        "the landing cracked bonds: {}",
        grains.len()
    );
    for g in &grains {
        assert!(g.y > -0.1, "on the floor, not through it: {g}");
        assert!(g.length() < 6.0, "near where it landed: {g}");
    }
}
