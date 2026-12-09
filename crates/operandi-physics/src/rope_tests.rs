//! Ropes and soft bodies (stage 6, deformables): a rope hangs from its
//! pin at its length, drapes over a ball, a soft body keeps its shape when
//! it lands and tumbles, a plain closed cloth doesn't; bad ropes are
//! refused; resuming matches.

use std::sync::atomic::AtomicBool;

use crate::cloth_tests::{CLOTH, SECOND, cloth, cube, length, run, scene};
use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

/// A straight rope of `n` points, `size` metres long along X from
/// `start`.
fn rope(n: u32, size: f32, start: Vec3) -> ClothDesc {
    let points = (0..n)
        .map(|i| {
            [
                start[0] + size * i as f32 / (n - 1) as f32,
                start[1],
                start[2],
            ]
        })
        .collect();
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, Vec::new());
    desc.lines = (0..n - 1).map(|i| [i, i + 1]).collect();
    desc
}

fn rope_length(points: &[Vec3]) -> f32 {
    points.windows(2).map(|w| length(w[0], w[1])).sum()
}

#[test]
fn a_rope_hangs_from_its_pin_at_its_length() {
    let mut desc = rope(21, 2.0, [0.0, 3.0, 0.0]);
    desc.pinned = vec![0];
    let sim = run(scene(desc, 2 * SECOND), 2 * SECOND);
    let c = cloth(&sim, 2 * SECOND);
    assert_eq!(c.positions[0], [0.0, 3.0, 0.0], "the pin holds");
    // It still swings after two seconds, so look at how far the end is.
    let end = c.positions[20];
    let reach = length(end, [0.0, 3.0, 0.0]);
    assert!(end[1] < 1.6, "it swung down below the pin: {end:?}");
    assert!(
        reach > 1.8 && reach < 2.1,
        "the end hangs at about 2 m: {reach}"
    );
    let stretched = rope_length(&c.positions);
    assert!(
        (stretched - 2.0).abs() < 0.1,
        "about its length: {stretched}"
    );
}

#[test]
fn a_rope_drapes_over_a_ball() {
    let mut setup = scene(rope(31, 3.0, [-1.5, 1.5, 0.0]), 2 * SECOND);
    setup
        .bodies
        .push(body(10, BodyKind::Static, [0.0, 0.5, 0.0]));
    setup
        .colliders
        .push(collider(BodyId(10), ColliderShape::Sphere { radius: 0.5 }));
    let sim = run(setup, 2 * SECOND);
    let c = cloth(&sim, 2 * SECOND);
    let middle = c.positions[15];
    assert!(
        middle[1] > 0.95 && middle[1] < 1.1,
        "the middle rests on the ball: {middle:?}"
    );
    for end in [c.positions[0], c.positions[30]] {
        assert!(end[1] < 0.5, "the ends hang down the sides: {end:?}");
    }
    let lowest = c.positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
    assert!(lowest > -0.01, "nothing through the floor: {lowest}");
}

/// A soft cube of side 0.5 dropped on the edge of a box below it.
fn soft_cube(shape: f32) -> SimSetup {
    let (points, triangles) = cube(0.5, [0.2, 1.5, 0.1]);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.stretch_compliance = 0.01;
    desc.bend_compliance = 1.0;
    desc.shape_stiffness = shape;
    desc.mass_per_area = 2.0;
    let mut setup = scene(desc, 2 * SECOND);
    setup
        .bodies
        .push(body(10, BodyKind::Static, [-0.5, 0.25, 0.0]));
    setup.colliders.push(collider(
        BodyId(10),
        ColliderShape::Box {
            half_extents: [0.5, 0.25, 0.5],
        },
    ));
    setup
}

/// The cube's twelve edges as point pairs (`cube`'s numbering).
const CUBE_EDGES: [(usize, usize); 12] = [
    (0, 1),
    (2, 3),
    (4, 5),
    (6, 7),
    (0, 2),
    (1, 3),
    (4, 6),
    (5, 7),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];

#[test]
fn a_soft_body_keeps_its_shape_as_it_lands_and_tumbles() {
    let sim = run(soft_cube(0.6), 2 * SECOND);
    let c = cloth(&sim, 2 * SECOND);
    for (a, b) in CUBE_EDGES {
        let edge = length(c.positions[a], c.positions[b]);
        assert!(
            (edge - 0.5).abs() < 0.08,
            "edge {a}-{b} keeps its length: {edge}"
        );
    }
    let lowest = c.positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
    assert!(lowest > -0.02 && lowest < 0.1, "it came down: {lowest}");
    // Without keeping its shape the same cube gives way.
    let limp = run(soft_cube(0.0), 2 * SECOND);
    let l = cloth(&limp, 2 * SECOND);
    let worst = |p: &[Vec3]| {
        CUBE_EDGES
            .iter()
            .map(|&(a, b)| (length(p[a], p[b]) - 0.5).abs())
            .fold(0.0f32, f32::max)
    };
    assert!(
        worst(&l.positions) > worst(&c.positions),
        "the limp cube bends more: {} / {}",
        worst(&l.positions),
        worst(&c.positions)
    );
}

#[test]
fn bad_ropes_are_refused() {
    let mut desc = rope(3, 1.0, [0.0; 3]);
    desc.lines.push([1, 1]);
    assert!(Simulation::new(scene(desc, 3)).is_err(), "a line to itself");
    let mut desc = rope(3, 1.0, [0.0; 3]);
    desc.lines.push([2, 7]);
    assert!(Simulation::new(scene(desc, 3)).is_err(), "a missing point");
    let mut desc = rope(3, 1.0, [0.0; 3]);
    desc.lines.clear();
    assert!(
        Simulation::new(scene(desc, 3)).is_err(),
        "nothing to simulate"
    );
    let mut desc = rope(3, 1.0, [0.0; 3]);
    desc.shape_stiffness = 1.5;
    assert!(
        Simulation::new(scene(desc, 3)).is_err(),
        "keep shape above 1"
    );
}

#[test]
fn ropes_and_soft_bodies_resume_exactly() {
    for (n, setup) in [
        {
            let mut d = rope(11, 1.0, [0.0, 2.0, 0.0]);
            d.pinned = vec![0];
            scene(d, SECOND)
        },
        soft_cube(0.5),
    ]
    .into_iter()
    .enumerate()
    {
        let straight = run(setup.clone(), SECOND);
        let mut half = Simulation::new(setup.clone()).unwrap();
        half.advance_to(12, &AtomicBool::new(false), |_| {})
            .unwrap();
        let path = scratch(&format!("rope-resume-{n}")).join("r.opsim");
        half.save(&path, 1).unwrap();
        let mut resumed = Simulation::load(&path, 1, setup).unwrap();
        resumed
            .advance_to(SECOND, &AtomicBool::new(false), |_| {})
            .unwrap();
        assert_eq!(cloth(&straight, SECOND), cloth(&resumed, SECOND));
    }
}
