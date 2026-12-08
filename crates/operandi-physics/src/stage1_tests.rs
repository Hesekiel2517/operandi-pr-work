//! Stage 1 (Leo's part): hull, triangle mesh and decomposition colliders,
//! automatic box / sphere shapes, key thinning.

use std::sync::atomic::AtomicBool;

use crate::bake::{bake_keys, thin_keys, unwrap_euler, unwrap_quaternions};
use crate::fit::{DEFAULT_FIT_TOLERANCE, auto_shape, fit_primitive};
use crate::test_scenes::*;
use crate::*;

/// How close a body at rest is to where it should rest, metres.
const REST_TOLERANCE: f32 = 0.03;
/// VHACD works on voxels, so a decomposed body sits a little off.
const DECOMPOSITION_TOLERANCE: f32 = 0.06;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn y_of(sim: &Simulation, frame: i32, id: u64) -> f32 {
    sim.frame(frame)
        .unwrap()
        .state
        .body(BodyId(id))
        .unwrap()
        .pose
        .position[1]
}

/// The 8 corners of a box with these half sizes.
fn box_points(h: Vec3) -> Vec<Vec3> {
    (0..8)
        .map(|i| {
            let sign = |bit: usize| if i & bit != 0 { 1.0 } else { -1.0 };
            [sign(1) * h[0], sign(2) * h[1], sign(4) * h[2]]
        })
        .collect()
}

/// A closed box surface as triangles, facing outwards.
fn box_triangles() -> Vec<[u32; 3]> {
    let quads = [
        [1, 3, 7, 5],
        [0, 4, 6, 2],
        [2, 6, 7, 3],
        [0, 1, 5, 4],
        [4, 5, 7, 6],
        [0, 2, 3, 1],
    ];
    quads
        .iter()
        .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
        .collect()
}

/// A cube's surface subdivided `cuts` times along each edge: points only.
fn subdivided_cube(half: f32, cuts: usize) -> Vec<Vec3> {
    let steps = cuts + 1;
    let at = |k: usize| -half + 2.0 * half * k as f32 / steps as f32;
    let mut points = Vec::new();
    for i in 0..=steps {
        for j in 0..=steps {
            for k in 0..=steps {
                if [i, j, k].iter().any(|&v| v == 0 || v == steps) {
                    points.push([at(i), at(j), at(k)]);
                }
            }
        }
    }
    points
}

/// A UV sphere's points.
fn uv_sphere(radius: f32, centre: Vec3) -> Vec<Vec3> {
    let mut points = vec![
        [centre[0], centre[1] + radius, centre[2]],
        [centre[0], centre[1] - radius, centre[2]],
    ];
    for ring in 1..8 {
        let phi = std::f32::consts::PI * ring as f32 / 8.0;
        for s in 0..16 {
            let theta = std::f32::consts::TAU * s as f32 / 16.0;
            points.push([
                centre[0] + radius * phi.sin() * theta.cos(),
                centre[1] + radius * phi.cos(),
                centre[2] + radius * phi.sin() * theta.sin(),
            ]);
        }
    }
    points
}

/// A ground and one dynamic body (id 100) at 1.5 m with this shape.
fn drop_one(shape: ColliderShape, frame_end: i32) -> SimSetup {
    let mut setup = falling_cubes(1, frame_end);
    setup.bodies[1].start_pose.position[1] = 1.5;
    setup.colliders[1].shape = shape;
    setup
}

both_solvers! {
    fn a_hull_body_falls_and_rests() {
        let shape = ColliderShape::ConvexHull {
            points: box_points([0.5; 3]),
        };
        let sim = run(drop_one(shape, 72), 72);
        let y = y_of(&sim, 72, 100);
        assert!((y - 0.5).abs() < REST_TOLERANCE, "hull cube rests at {y}");
    }
}

both_solvers! {
    fn a_hull_takes_its_share_of_the_mass() {
        let hull = ColliderShape::ConvexHull {
            points: box_points([0.5; 3]),
        };
        let mut setup = drop_one(hull, 10);
        setup.bodies[1].mass = MassSpec::Mass(5.0);
        setup.validate().unwrap();
        run(setup, 10);
    }
}

both_solvers! {
    fn a_flat_hull_is_refused_with_a_reason() {
        let flat = ColliderShape::ConvexHull {
            points: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 1.0]],
        };
        let error = Simulation::new(drop_one(flat, 10)).err().unwrap();
        assert!(error.to_string().contains("no volume"), "{error}");
    }
}

#[test]
fn bad_mesh_points_are_refused() {
    let few = ColliderShape::ConvexHull {
        points: vec![[0.0; 3]; 3],
    };
    assert!(drop_one(few, 10).validate().is_err());
    let out_of_range = ColliderShape::ConvexDecomposition {
        points: box_points([0.5; 3]),
        triangles: vec![[0, 1, 99]],
    };
    assert!(drop_one(out_of_range, 10).validate().is_err());
}

both_solvers! {
    fn a_triangle_mesh_ground_holds_a_cube() {
        let mut setup = falling_cubes(1, 72);
        setup.colliders[0].shape = ColliderShape::TriMesh {
            points: vec![
                [-10.0, 0.5, -10.0],
                [10.0, 0.5, -10.0],
                [10.0, 0.5, 10.0],
                [-10.0, 0.5, 10.0],
            ],
            triangles: vec![[0, 2, 1], [0, 3, 2]],
        };
        // The ground body sits at y = -0.5, so the mesh surface is at y = 0.
        let sim = run(setup, 72);
        let y = y_of(&sim, 72, 100);
        assert!((y - 0.5).abs() < REST_TOLERANCE, "cube rests at {y}");
    }
}

both_solvers! {
    fn a_triangle_mesh_on_a_dynamic_body_is_refused() {
        let mesh = ColliderShape::TriMesh {
            points: box_points([0.5; 3]),
            triangles: box_triangles(),
        };
        let error = drop_one(mesh, 10).validate().unwrap_err();
        assert!(error.to_string().contains("hull or a decomposition"));
    }
}

both_solvers! {
    fn a_decomposed_body_falls_and_rests() {
        let shape = ColliderShape::ConvexDecomposition {
            points: box_points([0.5; 3]),
            triangles: box_triangles(),
        };
        let sim = run(drop_one(shape, 72), 72);
        let y = y_of(&sim, 72, 100);
        assert!((y - 0.5).abs() < DECOMPOSITION_TOLERANCE, "rests at {y}");
    }
}

both_solvers! {
    fn mesh_shapes_resume_exactly_from_a_checkpoint() {
        let hull = ColliderShape::ConvexHull {
            points: box_points([0.4, 0.5, 0.3]),
        };
        let straight = run(drop_one(hull.clone(), 40), 40);
        let mut sim = run(drop_one(hull.clone(), 40), 20);
        let path = crate::opsim_tests::scratch("mesh-resume").join("s.opsim");
        sim.save(&path, 1).unwrap();
        sim = Simulation::load(&path, 1, drop_one(hull, 40)).unwrap();
        sim.advance_to(40, &AtomicBool::new(false), |_| {}).unwrap();
        for f in 1..=40 {
            assert_eq!(
                sim.frame(f).unwrap().state,
                straight.frame(f).unwrap().state
            );
        }
    }
}

both_solvers! {
    fn mesh_colliders_draw_their_edges() {
        let hull = ColliderShape::ConvexHull {
            points: box_points([0.5; 3]),
        };
        let sim = run(drop_one(hull, 5), 1);
        let draw = sim.debug_draw(1, DebugDrawOptions::ALL).unwrap();
        let edges = draw.lines.iter().filter(|l| l.body == BodyId(100)).count();
        assert_eq!(edges, 18, "a triangulated cube: 12 sides and 6 diagonals");
        assert!(sim.to_usda().contains("def Mesh"));
    }
}

#[test]
fn a_subdivided_cube_is_recognised_as_a_box() {
    let mut points = subdivided_cube(0.5, 3);
    for p in &mut points {
        p[0] = p[0] * 2.0 + 1.0; // 2 m wide, centred at x = 1
    }
    let (shape, pose) = fit_primitive(&points, DEFAULT_FIT_TOLERANCE).unwrap();
    assert_eq!(
        shape,
        ColliderShape::Box {
            half_extents: [1.0, 0.5, 0.5]
        }
    );
    assert_eq!(pose.position, [1.0, 0.0, 0.0]);
}

#[test]
fn a_uv_sphere_is_recognised_as_a_sphere() {
    let points = uv_sphere(0.7, [0.0, 2.0, 0.0]);
    let (shape, pose) = fit_primitive(&points, DEFAULT_FIT_TOLERANCE).unwrap();
    let ColliderShape::Sphere { radius } = shape else {
        panic!("expected a sphere, got {shape:?}");
    };
    assert!((radius - 0.7).abs() < 1e-3);
    assert!((pose.position[1] - 2.0).abs() < 1e-3);
}

#[test]
fn a_flat_square_is_no_sphere() {
    // Its four corners are equally far from the centre, but it is a plane
    // (a ground made a collider once became a ball 4 m high).
    let square = vec![
        [-3.0, 0.0, -3.0],
        [-3.0, 0.0, 3.0],
        [3.0, 0.0, 3.0],
        [3.0, 0.0, -3.0],
    ];
    assert_eq!(fit_primitive(&square, DEFAULT_FIT_TOLERANCE), None);
}

#[test]
fn other_shapes_fall_back_to_a_hull() {
    // A wedge: half a box cut along its diagonal.
    let wedge = vec![
        [-0.5, -0.5, -0.5],
        [0.5, -0.5, -0.5],
        [-0.5, 0.5, -0.5],
        [-0.5, -0.5, 0.5],
        [0.5, -0.5, 0.5],
        [-0.5, 0.5, 0.5],
        [0.0, 0.0, 0.0],
    ];
    assert!(fit_primitive(&wedge, DEFAULT_FIT_TOLERANCE).is_none());
    let (shape, _) = auto_shape(&wedge, DEFAULT_FIT_TOLERANCE);
    assert!(matches!(shape, ColliderShape::ConvexHull { .. }));
    assert!(
        fit_primitive(&wedge[..3], DEFAULT_FIT_TOLERANCE).is_none(),
        "too few points"
    );
}

#[test]
fn a_straight_line_needs_two_keys() {
    let frames: Vec<i32> = (1..=50).collect();
    let x: Vec<f32> = frames.iter().map(|&f| 0.1 * f as f32).collect();
    assert_eq!(thin_keys(&frames, &[x], &[1e-4]), vec![0, 49]);
}

#[test]
fn keys_follow_the_motion_within_the_tolerance() {
    let sim = run(falling_cubes(1, 96), 96);
    let (frames, poses) = sim.body_track(BodyId(100));
    let channels: Vec<Vec<f32>> = (0..3)
        .map(|i| poses.iter().map(|p| p.position[i]).collect())
        .collect();
    let tolerance = 1e-3;
    let baked = bake_keys(BodyId(100), &frames, &channels, &[tolerance; 3]);
    let keys = &baked[1].keys; // y
    assert!(
        keys.len() < frames.len() / 3,
        "{} keys for {} frames",
        keys.len(),
        frames.len()
    );
    assert_eq!(keys.first().unwrap().frame, 1);
    assert_eq!(keys.last().unwrap().frame, 96);
    // Every frame between two keys sits within the tolerance of their line.
    for pair in keys.windows(2) {
        for f in pair[0].frame..=pair[1].frame {
            let t = (f - pair[0].frame) as f32 / (pair[1].frame - pair[0].frame) as f32;
            let line = pair[0].value + t * (pair[1].value - pair[0].value);
            let actual = channels[1][(f - 1) as usize];
            assert!((line - actual).abs() <= tolerance + 1e-6, "frame {f}");
        }
    }
    assert!(
        baked.iter().all(|b| b.keys.len() == keys.len()),
        "same frames on every channel"
    );
}

#[test]
fn channels_that_dont_fit_keep_every_frame() {
    let frames = [1, 2, 3, 4];
    let kept = thin_keys(&frames, &[vec![0.0; 4], vec![0.0; 3]], &[1.0, 1.0]);
    assert_eq!(kept, vec![0, 1, 2, 3]);
}

/// An open box (a cup) 2 m wide and 1 m tall around its origin: walls and
/// floor 0.2 m thick, the pit open at the top. Concave, so its hull would
/// fill the pit.
fn cup() -> ColliderShape {
    let ring = |half: f32, y: f32| -> Vec<Vec3> {
        vec![
            [-half, y, -half],
            [half, y, -half],
            [half, y, half],
            [-half, y, half],
        ]
    };
    let points: Vec<Vec3> = [
        ring(1.0, -0.5),
        ring(1.0, 0.5),
        ring(0.8, 0.5),
        ring(0.8, -0.3),
    ]
    .concat();
    let up = |_: usize| [0.0, 1.0, 0.0];
    let side = |i: usize| {
        let (a, b) = (points[i], points[(i + 1) % 4]);
        [a[0] + b[0], 0.0, a[2] + b[2]]
    };
    let inward = |i: usize| side(i).map(|v| -v);
    let mut quads: Vec<([u32; 4], Vec3)> = vec![([0, 1, 2, 3], [0.0, -1.0, 0.0])];
    let next = |i: usize| ((i + 1) % 4) as u32;
    for i in 0..4 {
        let k = i as u32;
        quads.push(([k, next(i), 4 + next(i), 4 + k], side(i)));
        quads.push(([4 + k, 4 + next(i), 8 + next(i), 8 + k], up(i)));
        quads.push(([8 + k, 8 + next(i), 12 + next(i), 12 + k], inward(i)));
    }
    quads.push(([12, 13, 14, 15], [0.0, 1.0, 0.0]));
    let triangles = quads
        .iter()
        .flat_map(|(q, out)| {
            [[q[0], q[1], q[2]], [q[0], q[2], q[3]]].map(|t| facing(&points, t, *out))
        })
        .collect();
    ColliderShape::ConvexDecomposition { points, triangles }
}

/// The triangle wound so its normal points along `out`.
fn facing(points: &[Vec3], t: [u32; 3], out: Vec3) -> [u32; 3] {
    let [a, b, c] = t.map(|i| points[i as usize]);
    let (u, v) = (sub(b, a), sub(c, a));
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let along = n[0] * out[0] + n[1] * out[1] + n[2] * out[2];
    if along < 0.0 { [t[0], t[2], t[1]] } else { t }
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// A cup (id 100) standing on the ground and a ball (id 101) dropped above
/// its pit.
fn ball_into_cup(frame_end: i32) -> SimSetup {
    let mut setup = falling_cubes(1, frame_end);
    setup.bodies[1].start_pose.position = [0.0, 0.5, 0.0];
    setup.colliders[1].shape = cup();
    setup
        .bodies
        .push(body(101, BodyKind::Dynamic, [0.0, 2.0, 0.0]));
    let ball = ColliderShape::Sphere { radius: 0.2 };
    setup.colliders.push(collider(BodyId(101), ball));
    setup
}

both_solvers! {
    fn a_ball_falls_into_a_decomposed_cup() {
        let sim = run(ball_into_cup(96), 96);
        let cup_y = y_of(&sim, 96, 100);
        assert!(
            (cup_y - 0.5).abs() < DECOMPOSITION_TOLERANCE,
            "cup at {cup_y}"
        );
        // In the pit the ball rests on the floor (y = 0.2) at about 0.4; on a
        // hull it would rest on the rim's plane at 1.2.
        let ball_y = y_of(&sim, 96, 101);
        assert!(ball_y < 0.6, "ball rests at {ball_y}, not in the pit");
    }
}

both_solvers! {
    fn built_mesh_shapes_are_kept_for_the_next_start() {
        let mut sim = Simulation::new(ball_into_cup(20)).unwrap();
        assert_eq!(sim.kept_shapes(), 1, "the cup; primitives aren't kept");
        // Moving the ball restarts the solver; the cup is reused, not rebuilt.
        let mut moved = ball_into_cup(20);
        moved.bodies[2].start_pose.position[0] = 0.1;
        sim.update_setup(moved.clone(), 1).unwrap();
        assert_eq!(sim.kept_shapes(), 1);
        // A cup that is now a box is forgotten.
        moved.colliders[1].shape = ColliderShape::Box {
            half_extents: [1.0, 0.5, 1.0],
        };
        sim.update_setup(moved, 1).unwrap();
        assert_eq!(sim.kept_shapes(), 0);
    }
}

#[test]
fn a_turn_past_half_a_turn_runs_on() {
    // Z angles as a per-frame conversion gives them while turning 0..360°.
    let mut angles: Vec<Vec3> = (0..=36)
        .map(|i| {
            let deg = (i * 10) as f32;
            let wrapped = if deg > 180.0 { deg - 360.0 } else { deg };
            [0.0, 0.0, wrapped.to_radians()]
        })
        .collect();
    unwrap_euler(&mut angles, 1);
    for (i, a) in angles.iter().enumerate() {
        let want = ((i * 10) as f32).to_radians();
        assert!((a[2] - want).abs() < 1e-4, "frame {i}: {}", a[2]);
    }
}

#[test]
fn an_euler_flip_is_undone() {
    // The same rotation twice, the second time as its twin solution.
    let a: Vec3 = [0.3, 1.4, -0.2];
    let twin: Vec3 = [
        a[0] + std::f32::consts::PI - std::f32::consts::TAU,
        std::f32::consts::PI - a[1],
        a[2] + std::f32::consts::PI,
    ];
    let mut angles = vec![a, twin];
    unwrap_euler(&mut angles, 1);
    for k in 0..3 {
        assert!((angles[1][k] - a[k]).abs() < 1e-5, "{:?}", angles[1]);
    }
}

#[test]
fn quaternions_stay_on_one_side() {
    let mut q = vec![
        [0.0, 0.0, 0.0, 1.0],
        [0.0, -0.1, 0.0, -0.995],
        [0.0, 0.2, 0.0, 0.98],
    ];
    unwrap_quaternions(&mut q);
    assert!(q.iter().all(|q| q[3] > 0.0), "{q:?}");
}

both_solvers! {
    fn outlines_follow_a_setup_change() {
        let mut sim = Simulation::new(ball_into_cup(5)).unwrap();
        let lines_of = |sim: &Simulation, id: u64| {
            let draw = sim.debug_draw(1, DebugDrawOptions::ALL).unwrap();
            draw.lines.iter().filter(|l| l.body == BodyId(id)).count()
        };
        let cup_lines = lines_of(&sim, 100);
        assert!(cup_lines > 12, "the cup's mesh edges: {cup_lines}");
        let mut boxed = ball_into_cup(5);
        boxed.colliders[1].shape = ColliderShape::Box {
            half_extents: [1.0, 0.5, 1.0],
        };
        sim.update_setup(boxed, 1).unwrap();
        assert_eq!(lines_of(&sim, 100), 12, "a box now");
        assert_eq!(lines_of(&sim, 101), 3 * 24, "the ball keeps its circles");
    }
}

/// The hull's corners: a subdivided cube's 98 points come down to its 8
/// corners; too few points come back as given.
#[test]
fn hull_points_keep_only_the_corners() {
    let corners = crate::fit::hull_points(&subdivided_cube(0.5, 4));
    assert_eq!(corners.len(), 8);
    assert!(
        corners
            .iter()
            .all(|p| p.iter().all(|v| (v.abs() - 0.5).abs() < 1e-6))
    );
    let few = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
    assert_eq!(crate::fit::hull_points(&few), few);
}
