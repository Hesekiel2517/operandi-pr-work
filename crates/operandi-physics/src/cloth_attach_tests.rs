//! Cloth and rope points attached to bodies (cloth_attach.rs) on both
//! solvers: a crane's rope holds a heavy load at about its length and lets
//! it swing, a rope follows its animated hook, a load pulls a light rope
//! taut, a sheet tied to a box drags it along; attachments are checked;
//! resuming matches.

use std::sync::atomic::AtomicBool;

use crate::cloth_tests::{CLOTH, SECOND, cloth, length, run, scene};
use crate::opsim_tests::scratch;
use crate::test_scenes::*;
use crate::*;

const HOOK: u64 = 10;
const LOAD: u64 = 11;

/// A rope of `n` points hanging `size` metres straight down from `top`.
fn hanging_rope(n: u32, size: f32, top: Vec3) -> ClothDesc {
    let points = (0..n)
        .map(|i| [top[0], top[1] - size * i as f32 / (n - 1) as f32, top[2]])
        .collect();
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, Vec::new());
    desc.lines = (0..n - 1).map(|i| [i, i + 1]).collect();
    desc
}

fn tie(body: u64, points: Vec<u32>) -> ClothAttachment {
    ClothAttachment {
        body: BodyId(body),
        points,
    }
}

fn state(sim: &Simulation, frame: i32, id: u64) -> BodyState {
    *sim.frame(frame).unwrap().state.body(BodyId(id)).unwrap()
}

/// A crane: a 2 m rope from a kinematic hook at 5 m, its lower end tied
/// to the top of a `kg` box (half size 0.25) pushed sideways by `swing`
/// m/s at the start.
fn crane(kg: f32, swing: f32, frames: i32) -> SimSetup {
    let mut desc = hanging_rope(21, 2.0, [0.0, 5.0, 0.0]);
    desc.attachments = vec![tie(HOOK, vec![0]), tie(LOAD, vec![20])];
    let mut setup = scene(desc, frames);
    setup
        .bodies
        .push(body(HOOK, BodyKind::Kinematic, [0.0, 5.0, 0.0]));
    setup.colliders.push(collider(
        BodyId(HOOK),
        ColliderShape::Box {
            half_extents: [0.1; 3],
        },
    ));
    let mut load = body(LOAD, BodyKind::Dynamic, [0.0, 2.75, 0.0]);
    load.mass = MassSpec::Mass(kg);
    load.start_velocity.linear = [swing, 0.0, 0.0];
    load.may_sleep = false;
    setup.bodies.push(load);
    setup.colliders.push(collider(
        BodyId(LOAD),
        ColliderShape::Box {
            half_extents: [0.25; 3],
        },
    ));
    setup
}

/// How far the load's top is from the hook.
fn reach(sim: &Simulation, frame: i32) -> f32 {
    let p = state(sim, frame, LOAD).pose;
    let top = rotate(p.rotation, [0.0, 0.25, 0.0]);
    let top = [
        p.position[0] + top[0],
        p.position[1] + top[1],
        p.position[2] + top[2],
    ];
    length(top, [0.0, 5.0, 0.0])
}

fn rotate(q: Quat, v: Vec3) -> Vec3 {
    let [x, y, z, w] = q;
    let t = [
        2.0 * (y * v[2] - z * v[1]),
        2.0 * (z * v[0] - x * v[2]),
        2.0 * (x * v[1] - y * v[0]),
    ];
    [
        v[0] + w * t[0] + (y * t[2] - z * t[1]),
        v[1] + w * t[1] + (z * t[0] - x * t[2]),
        v[2] + w * t[2] + (x * t[1] - y * t[0]),
    ]
}

both_solvers! {
    fn a_crane_rope_holds_a_heavy_load_at_its_length() {
        let sim = run(crane(20.0, 0.0, 3 * SECOND), 3 * SECOND);
        for frame in [SECOND, 2 * SECOND, 3 * SECOND] {
            let r = reach(&sim, frame);
            assert!((r - 2.0).abs() < 0.1, "within 5 % of 2 m at frame {frame}: {r}");
        }
        let c = cloth(&sim, 3 * SECOND);
        assert_eq!(c.positions[0], [0.0, 5.0, 0.0], "the hook holds its end");
        // Half a tonne on a rope of about 0.2 kg still hangs at its length.
        let sim = run(crane(500.0, 0.0, SECOND), SECOND);
        let r = reach(&sim, SECOND);
        assert!((r - 2.0).abs() < 0.1, "500 kg within 5 % of 2 m: {r}");
    }

    fn a_load_on_a_crane_rope_swings() {
        let sim = run(crane(20.0, 1.5, 3 * SECOND), 3 * SECOND);
        let xs: Vec<f32> = (1..=3 * SECOND).map(|f| state(&sim, f, LOAD).pose.position[0]).collect();
        let most = xs.iter().copied().fold(f32::MIN, f32::max);
        let least = xs.iter().copied().fold(f32::MAX, f32::min);
        assert!(most > 0.3 && least < -0.3, "swings both ways: {least} .. {most}");
        let r = reach(&sim, 3 * SECOND);
        assert!((r - 2.0).abs() < 0.12, "still about the rope's length: {r}");
    }

    fn a_rope_follows_its_animated_hook() {
        // The hook slides 1 m along X over a second; the rope's top end
        // rides with it, and a light rope (no load) trails behind.
        let mut desc = hanging_rope(11, 1.0, [0.0, 3.0, 0.0]);
        desc.attachments = vec![tie(HOOK, vec![0])];
        let mut setup = scene(desc, SECOND);
        setup.bodies.push(body(HOOK, BodyKind::Kinematic, [0.0, 3.0, 0.0]));
        setup.kinematic_tracks = vec![KinematicTrack {
            body: BodyId(HOOK),
            first_frame: 1,
            poses: (1..=SECOND)
                .map(|f| Pose::at([(f - 1) as f32 / (SECOND - 1) as f32, 3.0, 0.0]))
                .collect(),
        }];
        let sim = run(setup, SECOND);
        let c = cloth(&sim, SECOND);
        assert!(length(c.positions[0], [1.0, 3.0, 0.0]) < 1.0e-4, "on the hook: {:?}", c.positions[0]);
        let end = length(c.positions[10], [1.0, 3.0, 0.0]);
        assert!(end > 0.9 && end < 1.1, "the end hangs about 1 m off the hook: {end}");
    }

    fn a_sheet_tied_to_a_box_pulls_it_along() {
        // A box on the ground with a sheet's edge tied to it; the far
        // edge pinned to a kinematic bar that moves away drags the box.
        let n = 6;
        let mut points = Vec::new();
        for j in 0..n {
            for i in 0..n {
                points.push([0.3 + i as f32 * 0.2, 0.5, -0.5 + j as f32 * 0.2]);
            }
        }
        let mut triangles = Vec::new();
        for j in 0..n - 1 {
            for i in 0..n - 1 {
                let k = j * n + i;
                triangles.push([k, k + 1, k + n]);
                triangles.push([k + 1, k + n + 1, k + n]);
            }
        }
        let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
        desc.mass_per_area = 0.5;
        let near: Vec<u32> = (0..n).map(|j| j * n).collect();
        let far: Vec<u32> = (0..n).map(|j| j * n + n - 1).collect();
        desc.attachments = vec![tie(LOAD, near), tie(HOOK, far)];
        let mut setup = scene(desc, 2 * SECOND);
        let mut b = body(LOAD, BodyKind::Dynamic, [0.0, 0.25, 0.0]);
        b.mass = MassSpec::Mass(5.0);
        setup.bodies.push(b);
        setup.colliders.push(collider(BodyId(LOAD), ColliderShape::Box { half_extents: [0.25; 3] }));
        setup.bodies.push(body(HOOK, BodyKind::Kinematic, [1.3, 0.5, 0.0]));
        setup.kinematic_tracks = vec![KinematicTrack {
            body: BodyId(HOOK),
            first_frame: 1,
            poses: (1..=2 * SECOND)
                .map(|f| Pose::at([1.3 + 2.0 * (f - 1) as f32 / (2 * SECOND) as f32, 0.5, 0.0]))
                .collect(),
        }];
        let sim = run(setup, 2 * SECOND);
        let x = state(&sim, 2 * SECOND, LOAD).pose.position[0];
        assert!(x > 0.8, "dragged after the bar: {x}");
    }

    fn a_resumed_run_with_attachments_carries_on_exactly() {
        let setup = || {
            let mut setup = crane(20.0, 1.0, 60);
            setup.settings.checkpoint_interval = 10;
            setup
        };
        let straight = run(setup(), 60);
        let path = scratch("cloth-attach-resume").join("scene.opsim");
        run(setup(), 30).save(&path, 1).unwrap();
        let mut resumed = Simulation::load(&path, 1, setup()).unwrap();
        resumed.advance_to(60, &AtomicBool::new(false), |_| {}).unwrap();
        for frame in [31, 45, 60] {
            assert_eq!(
                resumed.frame(frame).unwrap().state,
                straight.frame(frame).unwrap().state,
                "frame {frame}"
            );
        }
    }
}

#[test]
fn bad_attachments_are_refused() {
    let mut setup = crane(20.0, 0.0, 10);
    setup.cloths[0].attachments[1].body = BodyId(99);
    let e = setup.validate().unwrap_err().to_string();
    assert!(e.contains("missing body"), "{e}");
    let mut setup = crane(20.0, 0.0, 10);
    setup.cloths[0].attachments[1].points = vec![21];
    let e = setup.validate().unwrap_err().to_string();
    assert!(e.contains("no point 21"), "{e}");
    let mut setup = crane(20.0, 0.0, 10);
    setup.cloths[0].pinned = vec![0];
    let e = setup.validate().unwrap_err().to_string();
    assert!(e.contains("both pinned and attached"), "{e}");
    let mut setup = crane(20.0, 0.0, 10);
    setup.cloths[0].attachments[1].points = vec![0];
    let e = setup.validate().unwrap_err().to_string();
    assert!(e.contains("attached twice"), "{e}");
}

/// A VBD sheet with its corners tied to a falling 1 kg box falls with
/// it. The VBD solve took the tied corners for light points while the
/// pull moved the box as heavy as both: each substep the springs moved
/// the corners far and the box took that as a blow, until both flew off
/// at about 90 m/s within a second.
#[test]
fn a_vbd_sheet_tied_to_a_falling_box_falls_with_it() {
    const BOX: u64 = 10;
    const FRAMES: i32 = 24;
    let (points, triangles) = crate::cloth_tests::grid(9, 1.0, [0.0, 30.0, 0.0], false);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.solver = ClothSolver::VBD;
    desc.attachments = vec![tie(BOX, vec![0, 8, 72, 80])];
    let mut setup = scene(desc, FRAMES);
    let mut gift = body(BOX, BodyKind::Dynamic, [0.0, 29.6, 0.0]);
    gift.mass = MassSpec::Mass(1.0);
    gift.may_sleep = false;
    setup.bodies.push(gift);
    setup.colliders.push(collider(
        BodyId(BOX),
        ColliderShape::Box {
            half_extents: [0.1; 3],
        },
    ));
    let sim = run(setup, FRAMES);
    let free = 9.81 * FRAMES as f32 / 24.0;
    for f in [6, 12, 18, FRAMES] {
        let fall = -state(&sim, f, BOX).velocity.linear[1];
        let sheet = cloth(&sim, f);
        let fastest = (sheet.velocities.iter())
            .map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
            .fold(0.0, f32::max);
        println!("frame {f}: box falls at {fall:.2} m/s, sheet at most {fastest:.2}");
        assert!(fall > 0.0 && fall < 1.1 * free, "frame {f}: box at {fall}");
        assert!(fastest < 2.0 * free, "frame {f}: sheet at {fastest}");
    }
}

/// A strip of cloth `nx` × `ny` points standing up from `base`, `size`
/// long, leaning out along `dir` (x, z); its first row is its base.
fn leaf(id: u64, base: Vec3, dir: [f32; 2], size: f32) -> ClothDesc {
    let (nx, ny) = (5usize, 9usize);
    let width = 0.5 * size;
    let points = (0..nx * ny)
        .map(|p| {
            let (u, v) = (
                (p % nx) as f32 / (nx - 1) as f32 - 0.5,
                (p / nx) as f32 / (ny - 1) as f32,
            );
            let out = 0.5 * v * size;
            [
                base[0] + dir[0] * out - dir[1] * u * width,
                base[1] + v * size,
                base[2] + dir[1] * out + dir[0] * u * width,
            ]
        })
        .collect();
    let mut triangles = Vec::new();
    for j in 0..ny - 1 {
        for i in 0..nx - 1 {
            let a = (j * nx + i) as u32;
            let (b, c, d) = (a + 1, a + nx as u32, a + nx as u32 + 1);
            triangles.push([a, c, b]);
            triangles.push([b, c, d]);
        }
    }
    let mut desc = ClothDesc::new(ClothId(id), points, triangles);
    desc.mass_per_area = 0.25;
    desc.collide = false;
    // No air, so nothing but the attachment holds a leaf back.
    desc.damping = 0.0;
    desc.drag_normal = 0.0;
    desc.drag_tangent = 0.0;
    desc.attachments = vec![tie(LOAD, (0..nx as u32).collect())];
    desc
}

both_solvers! {
    fn leaves_tied_to_one_falling_core_fall_with_it() {
        // A lettuce: light leaves tied to a small dynamic core. In free
        // fall nothing pulls them apart, so they keep falling with it.
        let frames = 16;
        let drop = 3.0;
        let mut setup = scene(leaf(CLOTH, [0.0, drop, 0.0], [1.0, 0.0], 0.12), frames);
        setup.cloths.push(leaf(CLOTH + 1, [0.0, drop, 0.0], [-1.0, 0.0], 0.12));
        let mut core = body(LOAD, BodyKind::Dynamic, [0.0, drop, 0.0]);
        core.mass = MassSpec::Density(900.0);
        core.may_sleep = false;
        setup.bodies.push(core);
        setup.colliders.push(collider(BodyId(LOAD), ColliderShape::Sphere { radius: 0.03 }));
        let sim = run(setup, frames);
        for frame in [4, 8, frames] {
            let v = state(&sim, frame, LOAD).velocity.linear;
            let all = &sim.frame(frame).unwrap().state.cloths;
            let off = (all.iter().flat_map(|c| c.velocities.iter()))
                .map(|p| length(*p, v))
                .fold(0.0f32, f32::max);
            let fall = (frame - 1) as f32 / SECOND as f32 * 9.81;
            println!("frame {frame}: core falls at {:.2} m/s (free fall {fall:.2}), leaves off it by {off:.3} m/s", -v[1]);
            assert!(off < 0.2, "frame {frame}: a leaf moves {off} m/s off the core");
            assert!((-v[1] - fall).abs() < 0.3, "frame {frame}: the core falls at {} m/s", -v[1]);
        }
    }
}

both_solvers! {
    fn leaves_touching_their_core_dont_push_it_away() {
        // The same lettuce with Push Bodies and collisions on: the leaves
        // grow from the same spot inside the core, so their roots start
        // inside it and inside each other. Neither the core nor the other
        // leaf may push them off.
        let frames = 16;
        let drop = 3.0;
        let touching = |id, dir| {
            let mut leaf = leaf(id, [0.0, drop, 0.0], dir, 0.12);
            leaf.collide = true;
            leaf.push_bodies = true;
            leaf
        };
        let mut setup = scene(touching(CLOTH, [1.0, 0.0]), frames);
        setup.cloths.push(touching(CLOTH + 1, [-1.0, 0.0]));
        let mut core = body(LOAD, BodyKind::Dynamic, [0.0, drop, 0.0]);
        core.mass = MassSpec::Density(900.0);
        core.may_sleep = false;
        setup.bodies.push(core);
        setup.colliders.push(collider(BodyId(LOAD), ColliderShape::Sphere { radius: 0.03 }));
        let sim = run(setup, frames);
        for frame in [2, 4, 8, frames] {
            let v = state(&sim, frame, LOAD).velocity.linear;
            let all = &sim.frame(frame).unwrap().state.cloths;
            let off = (all.iter().flat_map(|c| c.velocities.iter()))
                .map(|p| length(*p, v))
                .fold(0.0f32, f32::max);
            let fall = (frame - 1) as f32 / SECOND as f32 * 9.81;
            println!("frame {frame}: core falls at {:.2} m/s (free fall {fall:.2}), leaves off it by {off:.3} m/s", -v[1]);
            assert!(off < 0.2, "frame {frame}: a leaf moves {off} m/s off the core");
            assert!((-v[1] - fall).abs() < 0.3, "frame {frame}: the core falls at {} m/s", -v[1]);
        }
    }
}

both_solvers! {
    fn a_lettuce_lands_and_settles() {
        // Ten leaves round a core dropped 0.8 m land and stay down.
        let frames = 36;
        let drop = 0.8;
        let mut setup = scene(leaf(CLOTH, [0.0, drop, 0.0], [1.0, 0.0], 0.12), frames);
        setup.cloths.clear();
        for n in 0..10 {
            let a = n as f32 * 2.399 + 0.3;
            let mut leaf = leaf(CLOTH + n, [0.0, drop - 0.02, 0.0], [a.cos(), a.sin()], 0.12);
            leaf.collide = true;
            leaf.thickness = 0.002;
            setup.cloths.push(leaf);
        }
        let mut core = body(LOAD, BodyKind::Dynamic, [0.0, drop, 0.0]);
        core.mass = MassSpec::Density(900.0);
        setup.bodies.push(core);
        setup.colliders.push(collider(BodyId(LOAD), ColliderShape::Sphere { radius: 0.03 }));
        let sim = run(setup, frames);
        for frame in [18, 24, frames] {
            let core = state(&sim, frame, LOAD);
            let all = &sim.frame(frame).unwrap().state.cloths;
            let fastest = (all.iter().flat_map(|c| c.velocities.iter()))
                .map(|p| length(*p, [0.0; 3]))
                .fold(0.0f32, f32::max);
            let y = core.pose.position[1];
            println!("frame {frame}: core at {y:.3} m, fastest leaf point {fastest:.2} m/s");
            // Each leaf moved the core as if it hung there alone: they
            // all corrected the same sag and threw it 70 m up.
            assert!((0.0..0.1).contains(&y), "frame {frame}: the core is at {y} m");
            assert!(fastest < 8.0, "frame {frame}: a leaf moves {fastest} m/s");
        }
    }
}
