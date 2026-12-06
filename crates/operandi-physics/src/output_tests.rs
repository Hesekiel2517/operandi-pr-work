//! Debug drawing, the USD layer and the headless runner.

use std::sync::atomic::AtomicBool;

use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

/// Edges of a box outline.
const BOX_EDGES: usize = 12;

fn run(setup: SimSetup, to: i32) -> Simulation {
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(to, &AtomicBool::new(false), |_| {}).unwrap();
    sim
}

fn count(draw: &DebugDraw, kind: DebugKind) -> usize {
    draw.lines.iter().filter(|l| l.kind == kind).count()
        + draw.points.iter().filter(|p| p.kind == kind).count()
        + draw.arrows.iter().filter(|a| a.kind == kind).count()
}

both_solvers! {
    fn colliders_are_outlined_where_their_bodies_are() {
        let sim = run(falling_cubes(1, 10), 5);
        let draw = sim.debug_draw(5, DebugDrawOptions::ALL).unwrap();
        let cube: Vec<&DebugLine> = draw
            .lines
            .iter()
            .filter(|l| l.body == BodyId(100))
            .collect();
        assert_eq!(cube.len(), BOX_EDGES);
        let centre = sim
            .frame(5)
            .unwrap()
            .state
            .body(BodyId(100))
            .unwrap()
            .pose
            .position;
        for line in cube {
            for p in [line.from, line.to] {
                let d: f32 = (0..3)
                    .map(|i| (p[i] - centre[i]).powi(2))
                    .sum::<f32>()
                    .sqrt();
                assert!(
                    (d - 0.75_f32.sqrt()).abs() < 1e-4,
                    "corners are half a diagonal away"
                );
            }
        }
    }
}

#[test]
fn round_shapes_have_closed_outlines() {
    let sim = run(mixed_shapes(5), 1);
    let draw = sim.debug_draw(1, DebugDrawOptions::ALL).unwrap();
    let sphere = draw.lines.iter().filter(|l| l.body == BodyId(200)).count();
    let capsule = draw.lines.iter().filter(|l| l.body == BodyId(201)).count();
    assert_eq!(sphere, 3 * 24, "three circles");
    assert!(capsule > 4, "rings, caps and four sides");
}

both_solvers! {
    fn resting_bodies_show_contacts_and_sleep_falling_ones_velocity() {
        let sim = run(falling_cubes(1, 120), 120);
        let falling = sim.debug_draw(5, DebugDrawOptions::ALL).unwrap();
        assert_eq!(
            count(&falling, DebugKind::Velocity),
            1,
            "the cube, not the ground"
        );
        assert_eq!(count(&falling, DebugKind::Contact), 0);
        let resting = sim.debug_draw(120, DebugDrawOptions::ALL).unwrap();
        assert!(
            count(&resting, DebugKind::Contact) >= 2,
            "a point and its normal"
        );
        assert!(count(&resting, DebugKind::Sleep) >= 1);
        let normal = resting
            .arrows
            .iter()
            .find(|a| a.kind == DebugKind::Contact)
            .unwrap();
        assert!(
            (normal.to[1] - normal.from[1]).abs() > 0.1,
            "the normal points up or down"
        );
    }
}

#[test]
fn switched_off_kinds_are_not_built() {
    let sim = run(falling_cubes(1, 120), 120);
    let none = DebugDrawOptions {
        colliders: false,
        contacts: false,
        velocities: false,
        sleep: false,
        constraints: false,
    };
    assert_eq!(sim.debug_draw(120, none).unwrap(), DebugDraw::default());
    assert!(
        sim.debug_draw(500, DebugDrawOptions::ALL).is_none(),
        "missing frame"
    );
}

both_solvers! {
    fn the_usd_layer_has_time_samples_for_moving_bodies() {
        let sim = run(falling_cubes(1, 10), 10);
        let usda = sim.to_usda();
        assert!(usda.starts_with("#usda 1.0"));
        assert!(usda.contains("framesPerSecond = 24"));
        assert!(usda.contains("endTimeCode = 10"));
        assert!(usda.contains("def Xform \"body_100\""));
        assert!(usda.contains("xformOp:translate.timeSamples"));
        assert!(usda.contains("    10: ("), "a sample for the last frame");
        // The ground doesn't move: a plain value, real part of the quaternion first.
        assert!(usda.contains("float3 xformOp:translate = (0, -0.5, 0)"));
        assert!(usda.contains("quatf xformOp:orient = (1, 0, 0, 0)"));
        assert!(usda.contains("def Mesh \"collider_0\""));
        assert!(usda.contains("point3f[] points = [(-20, -0.5, -20), (20, -0.5, -20)"));
    }
}

#[test]
fn the_runner_writes_a_cache_and_a_usd_layer() {
    let dir = scratch("runner");
    let setup_path = dir.join("drop.json");
    std::fs::write(
        &setup_path,
        serde_json::to_string(&mixed_shapes(24)).unwrap(),
    )
    .unwrap();
    let report = runner::run(&setup_path, &dir.join("out"), |_| {}).unwrap();
    assert_eq!(report.frames, 24);
    assert!(report.usda.ends_with("out/drop.usda"));
    let blocks = opsim::read_all(&report.opsim).unwrap();
    assert_eq!(blocks[0].key, runner::RUNNER_SOLVER_KEY);
    assert_eq!(blocks[0].frame_count(), 24);
    assert!(
        std::fs::read_to_string(&report.usda)
            .unwrap()
            .contains("def Mesh")
    );

    std::fs::write(&setup_path, "{ not json").unwrap();
    assert!(runner::run(&setup_path, &dir, |_| {}).is_err());
}

#[test]
fn the_example_setups_are_valid() {
    let texts = [
        include_str!("../setups/falling_shapes.json"),
        include_str!("../setups/showcase.json"),
    ];
    for text in texts {
        let setup: SimSetup = serde_json::from_str(text).unwrap();
        setup.validate().unwrap();
    }
}

/// Every collider mesh is closed and its polygons face outwards.
#[test]
fn collider_meshes_face_outwards() {
    use crate::collider_mesh::shape_mesh;
    let shapes = [
        ColliderShape::Box {
            half_extents: [0.5, 1.0, 2.0],
        },
        ColliderShape::Sphere { radius: 1.0 },
        ColliderShape::Capsule {
            half_height: 1.0,
            radius: 0.5,
        },
    ];
    for shape in shapes {
        let mesh = shape_mesh(&shape);
        let mut edges = std::collections::HashMap::new();
        for polygon in &mesh.polygons {
            let p: Vec<Vec3> = polygon.iter().map(|&i| mesh.points[i as usize]).collect();
            let mut normal = [0.0f32; 3];
            let mut centre = [0.0f32; 3];
            for (k, a) in p.iter().enumerate() {
                let b = p[(k + 1) % p.len()];
                normal[0] += (a[1] - b[1]) * (a[2] + b[2]);
                normal[1] += (a[2] - b[2]) * (a[0] + b[0]);
                normal[2] += (a[0] - b[0]) * (a[1] + b[1]);
                (0..3).for_each(|i| centre[i] += a[i] / p.len() as f32);
            }
            let outward: f32 = (0..3).map(|i| normal[i] * centre[i]).sum();
            assert!(outward > 0.0, "{shape:?}: polygon {polygon:?} faces in");
            for k in 0..polygon.len() {
                let edge = (polygon[k], polygon[(k + 1) % polygon.len()]);
                *edges.entry(edge).or_insert(0) += 1;
            }
        }
        for (&(a, b), &n) in &edges {
            assert_eq!(n, 1, "{shape:?}: edge {a}-{b} used twice the same way");
            assert!(edges.contains_key(&(b, a)), "{shape:?}: open edge {a}-{b}");
        }
    }
}
