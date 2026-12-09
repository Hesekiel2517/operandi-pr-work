//! Opening a scene saved before Mesh Stack falloffs were read in item
//! space (native version 110, FLS-Q-OLD, Jason 2026-12-09: fix on open):
//! each linked falloff is placed so its mesh looks as it did.
use crate::mesh_stack_tools::{add, add_falloff, ok, with_base};
use glam::{DMat4, DQuat, DVec3};
use operandi_core::*;
use serde_json::json;
use std::f64::consts::FRAC_PI_4;

/// Room for floating-point noise only.
const SAME: f64 = 1e-6;
/// The last version that read falloffs in the world.
const WORLD_SPACE_VERSION: u64 = 109;

fn segmented() -> Mesh {
    segmented_cube(DVec3::ZERO, DVec3::ONE, [4, 4, 4]).unwrap()
}
fn radial() -> Falloff {
    Falloff::Radial(RadialFalloff {
        center: DVec3::new(0.3, 0.2, 0.1),
        size: DVec3::splat(0.6),
        ..Default::default()
    })
}
fn max_difference(a: &Mesh, b: &Mesh) -> f64 {
    assert_eq!(a.vertices.len(), b.vertices.len());
    (a.vertices.iter().zip(&b.vertices))
        .map(|(p, q)| p.distance(*q))
        .fold(0., f64::max)
}
/// A Push op on a segmented cube shaped by a Radial falloff: the editor,
/// the mesh item and the falloff item.
fn pushed() -> (Editor, u64, u64) {
    let (mut e, id) = with_base(segmented());
    let op = add(&mut e, id, "xfrm.push.item", json!({ "dist": 0.2 }));
    let f = add_falloff(&mut e, op, radial());
    (e, id, f)
}
/// The mesh's transform before version 110: X + 3, Y turned 45°.
fn moved() -> Transform {
    Transform {
        translation: DVec3::new(3., 0., 0.),
        rotation: DVec3::new(0., FRAC_PI_4, 0.),
        ..Default::default()
    }
}
/// `scene` saved, its file stamped `version`, and opened again.
fn reopened_as(scene: &Scene, version: u64) -> Editor {
    let bytes = persistence::encode(scene).unwrap();
    let mut doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    doc["version"] = version.into();
    let scene = persistence::decode(&serde_json::to_vec(&doc).unwrap()).unwrap();
    Editor {
        scene,
        ..Default::default()
    }
}
fn version_of(scene: &Scene) -> u64 {
    let bytes = persistence::encode(scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    doc["version"].as_u64().unwrap()
}
fn local(e: &Editor, id: u64) -> DMat4 {
    e.scene.local_matrix(e.scene.item(id).unwrap())
}

/// The old Add copied the mesh's transform into the falloff; read in the
/// world, that gave the shape of a mesh at the origin with an untouched
/// falloff. Opened now, the falloff has no transform and the shape is
/// the same.
#[test]
fn an_old_falloff_that_copied_its_moved_mesh_acts_as_it_did() {
    let (reference, rid, _) = pushed();
    let expected = ok(&reference, rid);
    assert!(max_difference(&expected, &segmented()) > 0.01);

    let (mut e, id, f) = pushed();
    e.scene.item_mut(id).unwrap().transform = moved();
    e.scene.item_mut(f).unwrap().transform = moved();
    // Without the fix the offset counts twice (FLS-Q-OLD).
    assert!(max_difference(&ok(&e, id), &expected) > 0.01);
    let opened = reopened_as(&e.scene, WORLD_SPACE_VERSION);
    assert_eq!(
        opened.scene.item(f).unwrap().transform,
        Transform::default()
    );
    let diff = max_difference(&ok(&opened, id), &expected);
    assert!(diff < SAME, "the old scene changed shape by {diff}");
    // Saved again, it is a version 110 scene and stays as it is.
    assert_eq!(version_of(&opened.scene), 110);
    let again = reopened_as(&opened.scene, 110);
    assert_eq!(again.scene.item(f).unwrap().transform, Transform::default());
}

/// A falloff moved off its mesh keeps its place relative to the mesh:
/// its new transform is `mesh_world⁻¹ · falloff_world`.
#[test]
fn an_old_falloff_moved_off_its_mesh_keeps_its_place_on_the_mesh() {
    let offset =
        DMat4::from_rotation_translation(DQuat::from_rotation_x(0.2), DVec3::new(0.1, -0.2, 0.3));
    let (mut reference, rid, rf) = pushed();
    reference.scene.item_mut(rf).unwrap().transform =
        item_shear::from_matrix(offset, &Transform::default()).unwrap();
    let expected = ok(&reference, rid);

    let (mut e, id, f) = pushed();
    e.scene.item_mut(id).unwrap().transform = moved();
    let world = moved().matrix() * offset;
    e.scene.item_mut(f).unwrap().transform =
        item_shear::from_matrix(world, &Transform::default()).unwrap();
    let opened = reopened_as(&e.scene, WORLD_SPACE_VERSION);
    assert!(local(&opened, f).abs_diff_eq(offset, 1e-9));
    let diff = max_difference(&ok(&opened, id), &expected);
    assert!(diff < SAME, "the old scene changed shape by {diff}");
}

/// The common case under a parent: mesh and falloff share a moved
/// parent and the same transform, so the falloff ends up untransformed.
#[test]
fn an_old_falloff_beside_its_mesh_under_a_parent_ends_up_untransformed() {
    let (reference, rid, _) = pushed();
    let expected = ok(&reference, rid);
    let (mut e, id, f) = pushed();
    e.scene.new_mesh().unwrap();
    let parent = e.scene.items.last().unwrap().id;
    e.scene.item_mut(parent).unwrap().transform = Transform {
        translation: DVec3::new(0., 1., -2.),
        rotation: DVec3::new(0.3, 0., 0.1),
        scale: DVec3::splat(1.5),
        ..Default::default()
    };
    for item in [id, f] {
        let item = e.scene.item_mut(item).unwrap();
        item.parent = Some(parent);
        item.transform = moved();
    }
    let opened = reopened_as(&e.scene, WORLD_SPACE_VERSION);
    assert_eq!(
        opened.scene.item(f).unwrap().transform,
        Transform::default()
    );
    assert!(max_difference(&ok(&opened, id), &expected) < SAME);
}

/// A scene made at the origin opens exactly as it was saved.
#[test]
fn an_old_scene_at_the_origin_is_unchanged() {
    let (e, id, _) = pushed();
    let before = ok(&e, id);
    let opened = reopened_as(&e.scene, WORLD_SPACE_VERSION);
    assert_eq!(opened.scene, reopened_as(&e.scene, 110).scene);
    assert_eq!(max_difference(&ok(&opened, id), &before), 0.);
}

/// A version 110 scene's falloff transform is already an item-space
/// placement and is left alone. A scene both readings shape the same
/// (everything at the origin) keeps its older number.
#[test]
fn a_new_scene_is_left_alone() {
    let (mut e, id, f) = pushed();
    e.scene.item_mut(id).unwrap().transform = moved();
    e.scene.item_mut(f).unwrap().transform = moved();
    let before = ok(&e, id);
    assert_eq!(version_of(&e.scene), 110);
    let opened = reopened_as(&e.scene, 110);
    assert_eq!(opened.scene.item(f).unwrap().transform, moved());
    assert_eq!(max_difference(&ok(&opened, id), &before), 0.);

    let (plain, _, _) = pushed();
    assert!(version_of(&plain.scene) < 110);
}

/// A falloff shared by two meshes with different transforms can match
/// only one: the first in the item order that uses it.
#[test]
fn a_shared_old_falloff_follows_its_first_user() {
    let (mut e, a, f) = pushed();
    e.scene.new_mesh().unwrap();
    let b = e.scene.items.last().unwrap().id;
    e.scene.item_mut(b).unwrap().mesh = segmented().into();
    let op = add(&mut e, b, "xfrm.push.item", json!({ "dist": 0.2 }));
    e.dispatch(Command::MeshOpFalloff(Box::new(
        meshop_tool_chain::FalloffEdit::Link { op, falloff: f },
    )))
    .unwrap();
    assert_eq!(e.scene.falloff_primary_user(f), Some(b), "b is selected");
    e.scene.item_mut(a).unwrap().transform = moved();
    e.scene.item_mut(b).unwrap().transform.translation = DVec3::new(0., 2., 0.);
    e.scene.item_mut(f).unwrap().transform = moved();
    let opened = reopened_as(&e.scene, WORLD_SPACE_VERSION);
    // `a` comes first in the item order: the falloff matches it.
    assert_eq!(
        opened.scene.item(f).unwrap().transform,
        Transform::default()
    );
}
