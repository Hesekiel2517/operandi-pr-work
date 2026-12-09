//! Mesh Stack falloffs read in the mesh item's own space (FLS-01..FLS-09,
//! falloff-local-space-2026-12-09): moving, turning or scaling the mesh
//! item never changes its evaluated mesh, and the falloff's own values
//! are item-space values.
use crate::mesh_stack_tools::{add, add_falloff, ok, with_base};
use glam::DVec3;
use operandi_core::*;
use serde_json::json;
use std::f64::consts::FRAC_PI_4;

/// FLS-03's bar: the measured difference is 0; this leaves room for
/// floating-point noise only.
const SAME: f64 = 1e-5;

/// A segmented cube, so a falloff's ramp shows inside each face.
fn segmented() -> Mesh {
    segmented_cube(DVec3::ZERO, DVec3::ONE, [4, 4, 4]).unwrap()
}
/// Full at Z = 0.5 + 0.5, nothing at Z = 0.5 - 0.5 (in item space).
fn linear_along_z(at: f64) -> Falloff {
    Falloff::Linear(LinearFalloff {
        start: DVec3::new(0., 0., at + 0.5),
        end: DVec3::new(0., 0., at - 0.5),
        ..Default::default()
    })
}
fn radial(at: DVec3) -> Falloff {
    Falloff::Radial(RadialFalloff {
        center: at,
        size: DVec3::splat(0.6),
        ..Default::default()
    })
}
fn max_difference(a: &Mesh, b: &Mesh) -> f64 {
    assert_eq!(a.vertices.len(), b.vertices.len());
    a.vertices
        .iter()
        .zip(&b.vertices)
        .map(|(p, q)| p.distance(*q))
        .fold(0., f64::max)
}
/// A Push op on a segmented cube shaped by `falloff`: the editor, the
/// mesh item and the falloff item.
fn pushed(falloff: Falloff) -> (Editor, u64, u64) {
    let (mut e, id) = with_base(segmented());
    let op = add(&mut e, id, "xfrm.push.item", json!({ "dist": 0.2 }));
    let f = add_falloff(&mut e, op, falloff);
    (e, id, f)
}
fn place(e: &mut Editor, id: u64, translation: DVec3, rotation: DVec3, scale: DVec3) {
    let t = &mut e.scene.item_mut(id).unwrap().transform;
    t.translation = translation;
    t.rotation = rotation;
    t.scale = scale;
}

/// FLS-01, FLS-03: move X+3, turn Y 45°, scale (2, 1, 0.5); the
/// item-space result stays put, for a Linear and a Radial falloff.
#[test]
fn moving_turning_and_scaling_the_item_keeps_its_result() {
    for falloff in [linear_along_z(0.), radial(DVec3::new(0.3, 0.2, 0.1))] {
        let (mut e, id, _) = pushed(falloff);
        let before = ok(&e, id);
        // The falloff does something, so the comparison means something.
        assert!(max_difference(&before, &segmented()) > 0.01);
        place(
            &mut e,
            id,
            DVec3::new(3., 0., 0.),
            DVec3::new(0., FRAC_PI_4, 0.),
            DVec3::new(2., 1., 0.5),
        );
        let after = ok(&e, id);
        let diff = max_difference(&before, &after);
        eprintln!("FLS-03 max point difference: {diff:e}");
        assert!(diff < SAME, "the item's own mesh moved by {diff}");
    }
}

/// FLS-02: a mesh at Z = 1 with the falloff at Z = 0.5 gives exactly the
/// item-space shape of a mesh at the origin with the falloff at Z = 0.5;
/// putting the falloff at Z = 1.5 ("following" the item in world terms)
/// gives another shape.
#[test]
fn the_falloffs_values_are_item_space_values() {
    let (e, id, _) = pushed(linear_along_z(0.5));
    let at_origin = ok(&e, id);
    let (mut moved, id, f) = pushed(linear_along_z(0.5));
    place(&mut moved, id, DVec3::Z, DVec3::ZERO, DVec3::ONE);
    let diff = max_difference(&at_origin, &ok(&moved, id));
    eprintln!("FLS-02 max point difference: {diff:e}");
    assert!(diff < SAME, "the falloff read world space: {diff}");
    let follow = ShapeWeights::new(linear_along_z(1.5), Vec::new()).unwrap();
    moved
        .dispatch(Command::MeshOpFalloff(Box::new(
            meshop_tool_chain::FalloffEdit::Set {
                falloff: f,
                layers: follow,
            },
        )))
        .unwrap();
    assert!(max_difference(&at_origin, &ok(&moved, id)) > 0.01);
}

/// FLS-04: turning the mesh and the falloff item by the same amount is
/// not the same as leaving both alone; only the falloff's own turn
/// counts.
#[test]
fn only_the_falloffs_own_turn_counts() {
    let quarter = DVec3::new(0., 2. * FRAC_PI_4, 0.);
    let (mut both, id, f) = pushed(linear_along_z(0.2));
    place(&mut both, f, DVec3::ZERO, quarter, DVec3::ONE);
    let falloff_only = ok(&both, id);
    place(&mut both, id, DVec3::ZERO, quarter, DVec3::ONE);
    let turned_both = ok(&both, id);
    assert!(max_difference(&falloff_only, &turned_both) < SAME);
    let (plain, id, _) = pushed(linear_along_z(0.2));
    assert!(max_difference(&ok(&plain, id), &turned_both) > 0.01);
}

/// FLS-09: a pure move of the item reuses the cached op results.
#[test]
fn moving_the_item_reruns_no_op() {
    let (mut e, id, _) = pushed(linear_along_z(0.));
    ok(&e, id);
    let runs = e.mesh_stack.op_runs();
    place(&mut e, id, DVec3::new(3., 1., 0.), DVec3::ZERO, DVec3::ONE);
    ok(&e, id);
    assert_eq!(
        e.mesh_stack.op_runs(),
        runs,
        "the item's move re-ran its stack"
    );
}

/// FLS-06/07/08: the falloff draws through its primary user's world
/// transform, a world point dragged maps back to the same item-space
/// point, and a falloff two items share follows the selected one, else
/// the first in the item order.
#[test]
fn the_falloff_draws_and_drags_with_its_primary_items_transform() {
    let (mut e, a, f) = pushed(linear_along_z(0.));
    place(
        &mut e,
        a,
        DVec3::new(3., 0., 0.),
        DVec3::new(0., FRAC_PI_4, 0.),
        DVec3::new(2., 1., 0.5),
    );
    place(&mut e, f, DVec3::new(0., 0.25, 0.), DVec3::ZERO, DVec3::ONE);
    let to_world = e.scene.falloff_to_world(f).unwrap();
    let world_a = e.scene.world_matrix(a).unwrap();
    // The falloff's own origin is drawn where item A's (0, 0.25, 0) is.
    let origin = to_world.transform_point3(DVec3::ZERO);
    assert!(origin.distance(world_a.transform_point3(DVec3::new(0., 0.25, 0.))) < SAME);
    // A drag's world point maps back to the falloff's own space exactly.
    let own = DVec3::new(0.3, -0.2, 0.7);
    let back = to_world
        .inverse()
        .transform_point3(to_world.transform_point3(own));
    assert!(back.distance(own) < SAME);

    // A second mesh shares the falloff.
    e.scene.new_mesh().unwrap();
    let b = e.scene.items.last().unwrap().id;
    e.scene.item_mut(b).unwrap().mesh = segmented().into();
    let op_b = add(&mut e, b, "xfrm.push.item", json!({ "dist": 0.2 }));
    e.dispatch(Command::MeshOpFalloff(Box::new(
        meshop_tool_chain::FalloffEdit::Link {
            op: op_b,
            falloff: f,
        },
    )))
    .unwrap();
    place(&mut e, b, DVec3::new(-4., 1., 0.), DVec3::ZERO, DVec3::ONE);
    // B is selected (the add selected it): B's transform.
    assert_eq!(e.scene.falloff_primary_user(f), Some(b));
    let placement = e.scene.item(f).unwrap().transform.matrix();
    let with_b = e.scene.world_matrix(b).unwrap() * placement;
    assert!(
        e.scene
            .falloff_to_world(f)
            .unwrap()
            .abs_diff_eq(with_b, SAME)
    );
    // Nothing selected: the first user in the item order, A.
    e.scene.select_item(None);
    assert_eq!(e.scene.falloff_primary_user(f), Some(a));
    assert!(
        e.scene
            .falloff_to_world(f)
            .unwrap()
            .abs_diff_eq(to_world, SAME)
    );
    // Each item still reads it in its own space (FLS-01): the same
    // falloff gives both cubes the same item-space shape.
    assert!(max_difference(&ok(&e, a), &ok(&e, b)) < SAME);
}
