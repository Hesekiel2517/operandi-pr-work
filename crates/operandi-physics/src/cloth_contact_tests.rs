//! Cloth against thin bodies (stage 6c): a coarse cloth and a rope whose
//! points all miss a thin rod still catch on it, because their triangles
//! and spans keep out of bodies too.

use crate::cloth_tests::{CLOTH, SECOND, cloth, grid, scene};
use crate::test_scenes::*;
use crate::*;

/// `setup` with a thin static rod along Z at x = 0.25, y = 0.5: between
/// the cloth's points, which sit at every half metre along X.
fn with_rod(mut setup: SimSetup) -> SimSetup {
    setup
        .bodies
        .push(body(10, BodyKind::Static, [0.25, 0.5, 0.0]));
    setup.colliders.push(collider(
        BodyId(10),
        ColliderShape::Box {
            half_extents: [0.02, 0.02, 1.5],
        },
    ));
    setup
}

fn highest(points: &[Vec3]) -> f32 {
    points.iter().map(|p| p[1]).fold(f32::MIN, f32::max)
}

#[test]
fn a_coarse_cloth_catches_on_a_thin_rod_between_its_points() {
    let (points, triangles) = grid(5, 2.0, [0.0, 1.0, 0.0], false);
    let desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    let sim = crate::cloth_tests::run(with_rod(scene(desc, 2 * SECOND)), 2 * SECOND);
    let c = cloth(&sim, 2 * SECOND);
    let top = highest(&c.positions);
    assert!(
        top > 0.45,
        "it hangs over the rod, not on the ground: {top}"
    );
}

#[test]
fn a_rope_catches_on_a_thin_rod_between_its_points() {
    let points = (0..5).map(|i| [-1.0 + 0.5 * i as f32, 1.0, 0.0]).collect();
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, Vec::new());
    desc.lines = (0..4).map(|i| [i, i + 1]).collect();
    let sim = crate::cloth_tests::run(with_rod(scene(desc, 2 * SECOND)), 2 * SECOND);
    let c = cloth(&sim, 2 * SECOND);
    let top = highest(&c.positions);
    assert!(
        top > 0.45,
        "it hangs over the rod, not on the ground: {top}"
    );
}
