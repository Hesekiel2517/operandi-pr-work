//! Showcase scenes, run by hand (`--ignored`): classic simulation set-ups
//! that other packages use to show off their solvers, rebuilt from the
//! general parts to find where ours fall short. Each prints numbers that
//! say how close it comes to what really happens, and with
//! `OPERANDI_PROBE_OUT` set writes every frame for a preview: points as
//! little-endian f32 triples (`<scene>_<frame>.bin`), body poses as seven
//! f32 each (position, then rotation x, y, z, w; `<scene>_bodies_<frame>.bin`).
//!
//! `OPERANDI_PROBE_SOLVER=avbd` runs the rigid-body scenes on AVBD instead
//! of Rapier; `OPERANDI_PROBE_SUBSTEPS` and `OPERANDI_PROBE_FRAMES`
//! override the step count and the length.

use std::sync::atomic::AtomicBool;

use crate::test_scenes::*;
use crate::*;

/// A number from the environment, or `default`.
pub(crate) fn env(name: &str, default: f32) -> f32 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

/// The probe's settings: `frames` long unless overridden, on the solver
/// and with the substeps the environment asks for.
pub(crate) fn probe_settings(frames: i32) -> SolverSettings {
    if std::env::var("OPERANDI_PROBE_SOLVER").is_ok_and(|v| v == "avbd") {
        use_method(SolverMethod::Avbd);
    }
    let mut settings = settings(env("OPERANDI_PROBE_FRAMES", frames as f32) as i32);
    settings.substeps = env("OPERANDI_PROBE_SUBSTEPS", settings.substeps as f32) as u32;
    settings
}

/// An empty setup with these settings.
pub(crate) fn empty(settings: SolverSettings) -> SimSetup {
    let mut setup = falling_cubes(0, settings.frame_end);
    setup.bodies.clear();
    setup.colliders.clear();
    setup.settings = settings;
    setup
}

pub(crate) fn out_dir() -> Option<std::path::PathBuf> {
    let dir = std::path::PathBuf::from(std::env::var_os("OPERANDI_PROBE_OUT")?);
    std::fs::create_dir_all(&dir).unwrap();
    Some(dir)
}

pub(crate) fn write_floats(name: String, floats: impl Iterator<Item = f32>) {
    let Some(dir) = out_dir() else { return };
    let bytes: Vec<u8> = floats.flat_map(f32::to_le_bytes).collect();
    std::fs::write(dir.join(name), bytes).unwrap();
}

pub(crate) fn dump_points(scene: &str, frame: i32, points: &[Vec3]) {
    write_floats(
        format!("{scene}_{frame:03}.bin"),
        points.iter().flatten().copied(),
    );
}

pub(crate) fn dump_bodies(scene: &str, frame: i32, bodies: &[BodyState]) {
    let floats = bodies
        .iter()
        .flat_map(|b| b.pose.position.into_iter().chain(b.pose.rotation));
    write_floats(format!("{scene}_bodies_{frame:03}.bin"), floats);
    write_floats(
        format!("{scene}_ids.bin"),
        bodies.iter().map(|b| b.id.0 as f32),
    );
}

/// The scene's setup as JSON, for the render example to rebuild shapes.
pub(crate) fn dump_setup(scene: &str, setup: &SimSetup) {
    let Some(dir) = out_dir() else { return };
    let json = serde_json::to_string(setup).unwrap();
    std::fs::write(dir.join(format!("{scene}_setup.json")), json).unwrap();
}

/// The active box of a smoke frame: dims, near corner and voxel size,
/// then density, temperature and flame over that box.
pub(crate) fn dump_smoke(scene: &str, frame: i32, smoke: &crate::SmokeFrame) {
    let dims = smoke.active_dims();
    let near = [0, 1, 2].map(|a| smoke.origin[a] + smoke.active_min[a] as f32 * smoke.voxel_size);
    let head = [
        dims[0] as f32,
        dims[1] as f32,
        dims[2] as f32,
        near[0],
        near[1],
        near[2],
        smoke.voxel_size,
        smoke.density.len() as f32,
        smoke.temperature.len() as f32,
        smoke.flame.len() as f32,
    ];
    let floats = head
        .into_iter()
        .chain(smoke.density.iter().copied())
        .chain(smoke.temperature.iter().copied())
        .chain(smoke.flame.iter().copied());
    write_floats(format!("{scene}_smoke_{frame:03}.bin"), floats);
}

/// Steps `sim` frame by frame to its end, calling `each` with every
/// frame's state, and returns the seconds it took.
pub(crate) fn run(sim: &mut Simulation, mut each: impl FnMut(i32, &FrameState)) -> f32 {
    let started = std::time::Instant::now();
    let (first, last) = (
        sim.setup().settings.frame_start,
        sim.setup().settings.frame_end,
    );
    for frame in first + 1..=last {
        sim.advance_to(frame, &AtomicBool::new(false), |_| {})
            .unwrap();
        each(frame, &sim.frame(frame).unwrap().state);
    }
    started.elapsed().as_secs_f32()
}

pub(crate) fn dynamic(id: u64, position: Vec3, density: f32) -> BodyDesc {
    let mut b = body(id, BodyKind::Dynamic, position);
    b.mass = MassSpec::Density(density);
    b
}

pub(crate) fn ball_joint(id: u64, body: u64, pivot: Vec3) -> ConstraintDesc {
    ConstraintDesc {
        id: ConstraintId(id),
        follows: None,
        body_a: BodyId(body),
        body_b: None,
        frame: Pose::at(pivot),
        kind: ConstraintKind::Ball,
        break_force: None,
        break_torque: None,
        collide_connected: false,
    }
}

// ---------------------------------------------------------------- cradle

/// Newton's cradle: five steel balls on strings, the first pulled out 30°.
/// A real cradle passes the swing through the still middle balls to the
/// last one, which rises almost as high; the middle ones barely move.
pub(crate) const CRADLE_BALLS: u64 = 5;
pub(crate) const CRADLE_RADIUS: f32 = 0.02;
pub(crate) const CRADLE_LENGTH: f32 = 0.2;
pub(crate) const CRADLE_PIVOT_Y: f32 = 0.3;

pub(crate) fn cradle_rest_x(i: u64) -> f32 {
    (i as f32 - 2.0) * (2.0 * CRADLE_RADIUS + 1.0e-4)
}

pub(crate) fn cradle_setup() -> SimSetup {
    let mut setup = empty(probe_settings(96));
    let angle = env("OPERANDI_CRADLE_ANGLE", 30.0).to_radians();
    for i in 0..CRADLE_BALLS {
        let id = 10 + i;
        let x = cradle_rest_x(i);
        let (dx, dy) = if i == 0 {
            (
                -CRADLE_LENGTH * angle.sin(),
                CRADLE_LENGTH * (1.0 - angle.cos()),
            )
        } else {
            (0.0, 0.0)
        };
        let mut ball = dynamic(
            id,
            [x + dx, CRADLE_PIVOT_Y - CRADLE_LENGTH + dy, 0.0],
            7800.0,
        );
        ball.may_sleep = false;
        setup.bodies.push(ball);
        let mut c = collider(
            BodyId(id),
            ColliderShape::Sphere {
                radius: CRADLE_RADIUS,
            },
        );
        c.friction = 0.0;
        c.restitution = env("OPERANDI_CRADLE_RESTITUTION", 0.98);
        setup.colliders.push(c);
        setup
            .constraints
            .push(ball_joint(id, id, [x, CRADLE_PIVOT_Y, 0.0]));
    }
    setup
}

#[test]
#[ignore = "a showcase scene, run by hand"]
pub(crate) fn newtons_cradle_probe() {
    let setup = cradle_setup();
    let start_height = setup.bodies[0].start_pose.position[1] - (CRADLE_PIVOT_Y - CRADLE_LENGTH);
    println!(
        "newton's cradle: {:?}, {} substeps, ball 1 lifted {:.1} mm",
        setup.settings.method,
        setup.settings.substeps,
        start_height * 1000.0
    );
    let mut sim = Simulation::new(setup).unwrap();
    let rest_y = CRADLE_PIVOT_Y - CRADLE_LENGTH;
    // Highest rise of the last ball and widest swing of the middle ones in
    // the first exchange (the first half second).
    let (mut last_rise, mut middle_swing) = (0.0_f32, 0.0_f32);
    let seconds = run(&mut sim, |frame, state| {
        dump_bodies("cradle", frame, &state.bodies);
        let dx: Vec<f32> = (0..CRADLE_BALLS as usize)
            .map(|i| state.bodies[i].pose.position[0] - cradle_rest_x(i as u64))
            .collect();
        if frame <= 13 {
            last_rise = last_rise.max(state.bodies[4].pose.position[1] - rest_y);
            for d in &dx[1..4] {
                middle_swing = middle_swing.max(d.abs());
            }
        }
        let shown: Vec<String> = dx.iter().map(|d| format!("{:6.1}", d * 1000.0)).collect();
        println!("frame {frame:3}: swing mm [{}]", shown.join(" "));
    });
    println!(
        "last ball rose {:.0} % as high as the first started; middle balls swung up to \
         {:.1} mm; {seconds:.2} s",
        100.0 * last_rise / start_height,
        middle_swing * 1000.0
    );
}

// ---------------------------------------------------------------- wall

/// A wrecking ball swings into a brick wall glued with breakable bonds.
/// The wall must stand still until the hit, then break into bricks and
/// clumps around the hole, not shatter as a whole or bounce the ball off.
pub(crate) const BRICK: Vec3 = [0.12, 0.035, 0.0575];
pub(crate) const WALL_COLUMNS: usize = 10;
pub(crate) const WALL_COURSES: usize = 12;
pub(crate) const WRECKING_RADIUS: f32 = 0.25;
pub(crate) const WRECKING_LENGTH: f32 = 3.0;

pub(crate) fn brick_centre(row: usize, column: usize) -> Vec3 {
    let offset = if row % 2 == 1 { BRICK[0] } else { 0.0 };
    let x = (column as f32 - 0.5 * (WALL_COLUMNS as f32 - 1.0)) * 2.0 * BRICK[0] + offset;
    [x, (2 * row + 1) as f32 * BRICK[1], 0.0]
}

/// A bond at the middle of each touching pair: side by side in a course,
/// or overlapping across a joint between courses.
pub(crate) fn wall_bonds(break_force: f32) -> Vec<ConstraintDesc> {
    let mut bonds = Vec::new();
    let id = |row: usize, column: usize| 100 + (row * WALL_COLUMNS + column) as u64;
    let mut bond = |a: u64, b: u64, at: Vec3| {
        bonds.push(ConstraintDesc {
            id: ConstraintId(1000 + bonds.len() as u64),
            follows: None,
            body_a: BodyId(a),
            body_b: Some(BodyId(b)),
            frame: Pose::at(at),
            kind: ConstraintKind::Bond,
            break_force: Some(break_force),
            break_torque: None,
            collide_connected: false,
        });
    };
    for row in 0..WALL_COURSES {
        for column in 0..WALL_COLUMNS {
            let p = brick_centre(row, column);
            if column + 1 < WALL_COLUMNS {
                bond(
                    id(row, column),
                    id(row, column + 1),
                    [p[0] + BRICK[0], p[1], 0.0],
                );
            }
            if row + 1 < WALL_COURSES {
                for other in 0..WALL_COLUMNS {
                    let q = brick_centre(row + 1, other);
                    if (q[0] - p[0]).abs() < 2.0 * BRICK[0] - 1e-4 {
                        let at = [0.5 * (p[0] + q[0]), p[1] + BRICK[1], 0.0];
                        bond(id(row, column), id(row + 1, other), at);
                    }
                }
            }
        }
    }
    bonds
}

pub(crate) fn wall_setup() -> (SimSetup, Vec3) {
    let mut setup = empty(probe_settings(72));
    let (ground, ground_collider) = ground();
    setup.bodies.push(ground);
    setup.colliders.push(ground_collider);
    for row in 0..WALL_COURSES {
        for column in 0..WALL_COLUMNS {
            let id = 100 + (row * WALL_COLUMNS + column) as u64;
            setup
                .bodies
                .push(dynamic(id, brick_centre(row, column), 1900.0));
            let mut c = collider(
                BodyId(id),
                ColliderShape::Box {
                    half_extents: BRICK,
                },
            );
            c.friction = 0.7;
            setup.colliders.push(c);
        }
    }
    setup.constraints = wall_bonds(env("OPERANDI_WALL_BOND", 1500.0));
    // A foundation: the bottom course glued to the ground as well.
    if env("OPERANDI_WALL_FOUNDATION", 1.0) > 0.0 {
        for column in 0..WALL_COLUMNS {
            let p = brick_centre(0, column);
            let mut bond = setup.constraints[0].clone();
            bond.id = ConstraintId(5000 + column as u64);
            bond.body_a = BodyId(100 + column as u64);
            bond.body_b = Some(GROUND_ID);
            bond.frame = Pose::at([p[0], 0.0, 0.0]);
            setup.constraints.push(bond);
        }
    }
    // The ball hangs so it would rest just inside the wall's face, pulled
    // back 40°: it meets the wall at about 3.7 m/s, 0.4 m up.
    let pivot = [0.0, 0.4 + WRECKING_LENGTH, -0.2 - BRICK[2]];
    let angle = env("OPERANDI_WALL_ANGLE", 40.0).to_radians();
    let at = [
        0.0,
        pivot[1] - WRECKING_LENGTH * angle.cos(),
        pivot[2] - WRECKING_LENGTH * angle.sin(),
    ];
    setup.bodies.push(dynamic(10, at, 7800.0));
    setup.colliders.push(collider(
        BodyId(10),
        ColliderShape::Sphere {
            radius: WRECKING_RADIUS,
        },
    ));
    setup.constraints.push(ball_joint(10, 10, pivot));
    (setup, pivot)
}

#[test]
#[ignore = "a showcase scene, run by hand"]
pub(crate) fn wrecking_ball_probe() {
    let (setup, _) = wall_setup();
    let bonds = setup.constraints.len() - 1;
    println!(
        "wrecking ball: {:?}, {} substeps, {} bricks, {bonds} bonds",
        setup.settings.method,
        setup.settings.substeps,
        WALL_COLUMNS * WALL_COURSES
    );
    let starts: Vec<Vec3> = setup.bodies.iter().map(|b| b.start_pose.position).collect();
    dump_setup("wall", &setup);
    let mut sim = Simulation::new(setup).unwrap();
    let mut last = std::time::Instant::now();
    let seconds = run(&mut sim, |frame, state| {
        dump_bodies("wall", frame, &state.bodies);
        // In id order: the ground, the ball, then the bricks.
        let bricks = &state.bodies[2..];
        let moved: Vec<f32> = bricks
            .iter()
            .zip(&starts[1..=WALL_COLUMNS * WALL_COURSES])
            .map(|(b, s)| {
                let d: Vec<f32> = (0..3).map(|a| b.pose.position[a] - s[a]).collect();
                (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
            })
            .collect();
        let max_move = moved.iter().copied().fold(0.0, f32::max);
        let loose = moved.iter().filter(|&&m| m > 0.05).count();
        // Bricks that moved though they lie more than 0.8 m from where the
        // ball hits: a real wall keeps those.
        let far = (moved.iter().enumerate())
            .filter(|&(i, &m)| {
                let s = starts[1 + i];
                m > 0.05 && (s[0] * s[0] + (s[1] - 0.4) * (s[1] - 0.4)).sqrt() > 0.8
            })
            .count();
        let ball = &state.bodies[1];
        let speed = ball
            .velocity
            .linear
            .iter()
            .map(|v| v * v)
            .sum::<f32>()
            .sqrt();
        println!(
            "frame {frame:3}: {:4} bonds broken, {loose:3} bricks moved > 5 cm ({far:3} far), \
             most {:7.1} mm, ball {speed:4.2} m/s at z {:6.3}, {:.2} s",
            state.broken.len(),
            max_move * 1000.0,
            ball.pose.position[2],
            last.elapsed().as_secs_f32()
        );
        last = std::time::Instant::now();
    });
    println!("{seconds:.1} s in all");
}

// ---------------------------------------------------------------- tablecloth

/// The tablecloth trick: a cloth under three plates and a cup is pulled
/// off the table over its front edge. Pulled fast, friction only has a
/// moment and the dishes stay within a few centimetres; pulled slowly, the
/// cloth drags them along. Which one happens needs the cloth to hold the
/// dishes up and pull on them.
pub(crate) const TABLE_TOP: f32 = 0.75;
pub(crate) const CLOTH_SPACING: f32 = 0.025;
/// The cloth: x from -0.5 to 0.5, z from -0.35 to the front edge at 0.55,
/// 0.15 past the table's front.
pub(crate) const CLOTH_SIZE: (f32, f32, f32) = (1.0, -0.35, 0.55);

/// A flat grid of points `spacing` apart, `nx` by `nz`, at height `y`,
/// from (x0, z0), and its triangles.
pub(crate) fn grid(nx: usize, nz: usize, origin: Vec3, spacing: f32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let mut points = Vec::new();
    for k in 0..nz {
        for i in 0..nx {
            let (x, z) = (i as f32 * spacing, k as f32 * spacing);
            points.push([origin[0] + x, origin[1], origin[2] + z]);
        }
    }
    let mut triangles = Vec::new();
    let at = |i: usize, k: usize| (k * nx + i) as u32;
    for k in 0..nz - 1 {
        for i in 0..nx - 1 {
            triangles.push([at(i, k), at(i, k + 1), at(i + 1, k)]);
            triangles.push([at(i + 1, k), at(i, k + 1), at(i + 1, k + 1)]);
        }
    }
    (points, triangles)
}

pub(crate) fn tablecloth_setup(pull_speed: f32) -> SimSetup {
    let mut setup = empty(probe_settings(60));
    setup
        .bodies
        .push(body(2, BodyKind::Static, [0.0, TABLE_TOP - 0.02, 0.0]));
    setup.colliders.push(collider(
        BodyId(2),
        ColliderShape::Box {
            half_extents: [0.6, 0.02, 0.4],
        },
    ));
    let (width, z0, z1) = CLOTH_SIZE;
    let nx = (width / CLOTH_SPACING) as usize + 1;
    let nz = ((z1 - z0) / CLOTH_SPACING) as usize + 1;
    let thickness = 0.005;
    let (points, triangles) = grid(
        nx,
        nz,
        [-0.5 * width, TABLE_TOP + thickness, z0],
        CLOTH_SPACING,
    );
    let mut cloth = ClothDesc::new(ClothId(1), points, triangles);
    cloth.thickness = thickness;
    cloth.friction = 0.3;
    cloth.substeps = 40;
    cloth.mass_per_area = 0.25;
    // The front row is held and pulled: still for half a second, then
    // forward and a little down, over the edge, at `pull_speed`.
    cloth.pinned = ((nz - 1) * nx..nz * nx).map(|i| i as u32).collect();
    let direction: Vec3 = [0.0, -0.3, 1.0];
    let length = (direction[1] * direction[1] + direction[2] * direction[2]).sqrt();
    let frames = setup.settings.frame_end;
    cloth.track = (1..=frames)
        .map(|f| {
            let t = ((f - 12) as f32 / 24.0).max(0.0);
            let s = (pull_speed * t).min(1.5);
            Pose::at([0.0, s * direction[1] / length, s * direction[2] / length])
        })
        .collect();
    cloth.track_first_frame = 1;
    setup.cloths.push(cloth);
    // Three plates in a row and a cup in front of the middle one, resting
    // on the cloth.
    let on_cloth = TABLE_TOP + 2.0 * thickness;
    for (n, x) in [-0.3_f32, 0.0, 0.3].into_iter().enumerate() {
        let id = 10 + n as u64;
        setup
            .bodies
            .push(dynamic(id, [x, on_cloth + 0.008, 0.0], 2400.0));
        let mut c = collider(BodyId(id), plate(0.11, 0.008));
        c.friction = 0.3;
        setup.colliders.push(c);
    }
    setup
        .bodies
        .push(dynamic(13, [0.0, on_cloth + 0.05, 0.2], 1200.0));
    let mut cup = collider(
        BodyId(13),
        ColliderShape::Box {
            half_extents: [0.04, 0.05, 0.04],
        },
    );
    cup.friction = 0.3;
    setup.colliders.push(cup);
    setup
}

/// A flat disc about y.
pub(crate) fn plate(radius: f32, half: f32) -> ColliderShape {
    const SIDES: usize = 24;
    let mut points = Vec::new();
    for s in 0..SIDES {
        let (sin, cos) = (s as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos();
        points.push([radius * cos, -half, radius * sin]);
        points.push([radius * cos, half, radius * sin]);
    }
    ColliderShape::ConvexHull { points }
}

#[test]
#[ignore = "a showcase scene, run by hand"]
pub(crate) fn tablecloth_probe() {
    for speed in [
        env("OPERANDI_CLOTH_FAST", 8.0),
        env("OPERANDI_CLOTH_SLOW", 0.5),
    ] {
        let setup = tablecloth_setup(speed);
        let starts: Vec<Vec3> = setup.bodies[1..]
            .iter()
            .map(|b| b.start_pose.position)
            .collect();
        println!(
            "tablecloth pulled at {speed} m/s: {:?}, {} cloth points",
            setup.settings.method,
            setup.cloths[0].points.len()
        );
        let mut sim = Simulation::new(setup).unwrap();
        let scene = format!("tablecloth_{speed}");
        let seconds = run(&mut sim, |frame, state| {
            dump_bodies(&scene, frame, &state.bodies);
            dump_points(&scene, frame, &state.cloths[0].positions);
            let dishes = &state.bodies[1..];
            let shown: Vec<String> = dishes
                .iter()
                .zip(&starts)
                .map(|(b, s)| {
                    let p = b.pose.position;
                    format!(
                        "dz {:6.1} dy {:5.1}",
                        (p[2] - s[2]) * 1000.0,
                        (p[1] - s[1]) * 1000.0
                    )
                })
                .collect();
            let cloth_z = state.cloths[0]
                .positions
                .iter()
                .map(|p| p[2])
                .fold(f32::MAX, f32::min);
            println!(
                "frame {frame:3}: cloth's back edge z {cloth_z:6.3}; dishes mm [{}]",
                shown.join(" | ")
            );
        });
        println!("{seconds:.1} s");
    }
}

// ---------------------------------------------------------------- hourglass

/// An hourglass: dry sand runs from the top bulb through a 12 mm neck. A
/// real one runs at a steady rate however full the top still is (the
/// Beverloo law: about C ρ √g D^2.5 with C ≈ 0.58), and the sand below
/// piles into a cone at its angle of repose.
pub(crate) const GLASS_HALF: f32 = 0.06;
pub(crate) const GLASS_RADIUS: f32 = 0.04;

/// The neck's radius; `OPERANDI_HOURGLASS_NECK` (m) overrides it.
pub(crate) fn neck_radius() -> f32 {
    env("OPERANDI_HOURGLASS_NECK", 0.006)
}

/// The glass's radius at height y (0 at the neck).
pub(crate) fn glass_radius(y: f32) -> f32 {
    let neck = neck_radius();
    let u = (y.abs() / (0.6 * GLASS_HALF)).min(1.0);
    let smooth = u * u * (3.0 - 2.0 * u);
    neck + (GLASS_RADIUS - neck) * smooth
}

/// The glass as a closed surface of revolution, facing in: the sand
/// lives on the side its normals point to.
pub(crate) fn hourglass_mesh() -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let rings = env("OPERANDI_HOURGLASS_RINGS", 48.0) as usize;
    let sides = rings;
    let mut points = Vec::new();
    for r in 0..=rings {
        let y = -GLASS_HALF + 2.0 * GLASS_HALF * r as f32 / rings as f32;
        let radius = glass_radius(y);
        for s in 0..sides {
            let (sin, cos) = (s as f32 / sides as f32 * std::f32::consts::TAU).sin_cos();
            points.push([radius * cos, y, radius * sin]);
        }
    }
    let mut triangles = Vec::new();
    let at = |r: usize, s: usize| (r * sides + s % sides) as u32;
    for r in 0..rings {
        for s in 0..sides {
            triangles.push([at(r, s), at(r, s + 1), at(r + 1, s)]);
            triangles.push([at(r, s + 1), at(r + 1, s + 1), at(r + 1, s)]);
        }
    }
    // Caps: a centre point at each end.
    for (ring, y) in [(0, -GLASS_HALF), (rings, GLASS_HALF)] {
        let centre = points.len() as u32;
        points.push([0.0, y, 0.0]);
        for s in 0..sides {
            let (a, b) = (at(ring, s), at(ring, s + 1));
            triangles.push(if ring == 0 {
                [centre, b, a]
            } else {
                [centre, a, b]
            });
        }
    }
    (points, triangles)
}

pub(crate) fn hourglass_setup() -> (SimSetup, f32) {
    let mut setup = empty(probe_settings(120));
    let (points, triangles) = hourglass_mesh();
    setup.bodies.push(body(2, BodyKind::Static, [0.0; 3]));
    setup.colliders.push(collider(
        BodyId(2),
        ColliderShape::TriMesh { points, triangles },
    ));
    let spacing = env("OPERANDI_HOURGLASS_SPACING", 0.0015);
    // The top bulb filled from just above the neck to 1 cm under the cap.
    let mut sand = Vec::new();
    let reach = (GLASS_RADIUS / spacing) as i32;
    let mut y = 0.004;
    while y < GLASS_HALF - 0.01 {
        let inside = glass_radius(y) - spacing;
        for i in -reach..=reach {
            for k in -reach..=reach {
                let (x, z) = (i as f32 * spacing, k as f32 * spacing);
                if x * x + z * z < inside * inside {
                    sand.push([x, y, z]);
                }
            }
        }
        y += spacing;
    }
    let material = MpmMaterial::Sand {
        friction_angle: env("OPERANDI_HOURGLASS_ANGLE", 33.0),
    };
    let margin = 0.005;
    let low = [
        -GLASS_RADIUS - margin,
        -GLASS_HALF - margin,
        -GLASS_RADIUS - margin,
    ];
    let high = [
        GLASS_RADIUS + margin,
        GLASS_HALF + margin,
        GLASS_RADIUS + margin,
    ];
    let mut desc = MpmDesc::new(
        MpmId(1),
        material,
        MpmSource::Points { points: sand },
        spacing,
        low,
        high,
    );
    desc.youngs_modulus = env("OPERANDI_HOURGLASS_STIFFNESS", desc.youngs_modulus);
    let grain_mass = desc.density * spacing.powi(3);
    setup.mpms.push(desc);
    (setup, grain_mass)
}

#[test]
#[ignore = "a showcase scene, run by hand"]
pub(crate) fn hourglass_probe() {
    let (setup, grain_mass) = hourglass_setup();
    let count = match &setup.mpms[0].source {
        MpmSource::Points { points } => points.len(),
        _ => 0,
    };
    let density = setup.mpms[0].density;
    let beverloo = 0.58 * density * 9.81_f32.sqrt() * (2.0 * neck_radius()).powf(2.5);
    println!(
        "hourglass: {count} points ({:.0} g), Beverloo rate {:.1} g/s",
        count as f32 * grain_mass * 1000.0,
        beverloo * 1000.0
    );
    dump_setup("hourglass", &setup);
    let mut sim = Simulation::new(setup).unwrap();
    let mut below_before = 0usize;
    let mut last = std::time::Instant::now();
    let seconds = run(&mut sim, |frame, state| {
        let sand = &state.mpms[0].positions;
        dump_points("hourglass", frame, sand);
        let below = sand.iter().filter(|p| p[1] < -0.002).count();
        let rate = (below - below_before) as f32 * grain_mass * 24.0;
        below_before = below;
        // The pile below: its height over the bottom at the middle and at
        // half the bulb's radius give its slope.
        let top_within = |r0: f32, r1: f32| {
            sand.iter()
                .filter(|p| {
                    p[1] < -0.01 && {
                        let r = (p[0] * p[0] + p[2] * p[2]).sqrt();
                        r >= r0 && r < r1
                    }
                })
                .map(|p| p[1])
                .fold(-GLASS_HALF, f32::max)
        };
        let (middle, side) = (top_within(0.0, 0.004), top_within(0.018, 0.022));
        let slope = ((middle - side) / 0.02).atan().to_degrees();
        let lost = sand
            .iter()
            .filter(|p| glass_radius(p[1]) < (p[0] * p[0] + p[2] * p[2]).sqrt() + 1e-4)
            .count();
        println!(
            "frame {frame:3}: {below:6} below, {:5.1} g/s, pile slope {slope:4.1}°, \
             {lost} outside the glass, {:.1} s",
            rate * 1000.0,
            last.elapsed().as_secs_f32()
        );
        last = std::time::Instant::now();
    });
    println!("{seconds:.0} s in all");
}

// ---------------------------------------------------------------- smoke ring

/// A smoke ring: one short puff of smoke blown out of a ball-shaped
/// nozzle into still air, without heat. A real puff rolls up into a ring
/// with a clear hole that drifts on for many times its own size and slows
/// only gently; numerical blur fills the hole and stops it early.
#[test]
#[ignore = "a showcase scene, run by hand"]
pub(crate) fn smoke_ring_probe() {
    let voxel = env("OPERANDI_RING_VOXEL", 0.01);
    let mut desc = SmokeDesc::new(SmokeId(1), [-0.25, -0.25, 0.0], [0.25, 0.25, 1.0], voxel);
    desc.heat_lift = 0.0;
    desc.density_weight = 0.0;
    desc.vorticity = env("OPERANDI_RING_VORTICITY", 0.3);
    let radius = 0.05;
    let mut puff = SmokeSource::new(SmokeShape::Sphere { radius }, Pose::at([0.0, 0.0, 0.1]));
    puff.density = 60.0;
    puff.temperature = 0.0;
    puff.velocity = [0.0, 0.0, env("OPERANDI_RING_SPEED", 1.5)];
    puff.start = 2;
    puff.end = 4;
    desc.sources.push(puff);
    let mut setup = empty(probe_settings(48));
    setup.settings.gravity = [0.0; 3];
    setup.smokes.push(desc);
    println!(
        "smoke ring: voxel {} mm, vorticity {}",
        voxel * 1000.0,
        setup.smokes[0].vorticity
    );
    let mut sim = Simulation::new(setup).unwrap();
    let mut last_z = 0.1;
    let seconds = run(&mut sim, |frame, state| {
        let smoke = &state.smokes[0];
        let ring = ring_shape(smoke);
        println!(
            "frame {frame:3}: centre z {:5.3} ({:4.2} m/s), ring radius {:4.1} cm, \
             hole {:3.0} % of the ring's density, {:.1} total",
            ring.z,
            (ring.z - last_z) * 24.0,
            ring.radius * 100.0,
            ring.hole * 100.0,
            ring.total
        );
        last_z = ring.z;
        let cloud: Vec<Vec3> = ring.points;
        dump_points("smoke_ring", frame, &cloud);
        dump_smoke("smoke_ring", frame, smoke);
    });
    println!("{seconds:.1} s");
}

pub(crate) struct Ring {
    total: f32,
    /// The densest slab across the axis, and the density-weighted radius
    /// within it.
    z: f32,
    radius: f32,
    /// Density on the axis against the densest ring voxel in the slab.
    hole: f32,
    /// Voxel centres with notable density, for a preview.
    points: Vec<Vec3>,
}

pub(crate) fn ring_shape(smoke: &crate::smoke::SmokeFrame) -> Ring {
    use crate::smoke::SmokeChannel::Density;
    let [nx, ny, nz] = smoke.dims;
    let dx = smoke.voxel_size;
    let centre = |i: u32, a: usize| smoke.origin[a] + (i as f32 + 0.5) * dx;
    let mut slabs = vec![0.0_f32; nz as usize];
    let mut points = Vec::new();
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                let d = smoke.value(Density, [i, j, k]);
                slabs[k as usize] += d;
                if d > 0.5 {
                    points.push([centre(i, 0), centre(j, 1), centre(k, 2)]);
                }
            }
        }
    }
    let total = slabs.iter().sum();
    let k0 = (0..nz as usize)
        .max_by(|&a, &b| slabs[a].total_cmp(&slabs[b]))
        .unwrap_or(0);
    let (mut weight, mut weighted_r, mut peak, mut axis, mut axis_n) = (0.0, 0.0, 0.0_f32, 0.0, 0);
    for k in k0.saturating_sub(2)..(k0 + 3).min(nz as usize) {
        for j in 0..ny {
            for i in 0..nx {
                let d = smoke.value(Density, [i, j, k as u32]);
                let r = centre(i, 0).hypot(centre(j, 1));
                weight += d;
                weighted_r += d * r;
                peak = peak.max(d);
                if r < 1.5 * dx {
                    axis += d;
                    axis_n += 1;
                }
            }
        }
    }
    Ring {
        total,
        z: centre(k0 as u32, 2),
        radius: weighted_r / weight.max(1e-9),
        hole: axis / axis_n.max(1) as f32 / peak.max(1e-9),
        points,
    }
}

// ---------------------------------------------------------------- candle

/// A candle flame, and a ball thrown through it. A real candle burns as a
/// steady, narrow teardrop a few centimetres tall that flickers a little;
/// the ball tears it sideways into its wake, nothing burns inside the
/// ball, and within a fraction of a second the flame stands again.
pub(crate) const WICK: Vec3 = [0.0, 0.02, 0.0];
pub(crate) const CANDLE_BALL: f32 = 0.012;

pub(crate) fn candle_setup() -> SimSetup {
    let voxel = env("OPERANDI_CANDLE_VOXEL", 0.002);
    let mut desc = SmokeDesc::new(SmokeId(1), [-0.05, 0.0, -0.05], [0.05, 0.16, 0.05], voxel);
    desc.fire = Some(FireSettings {
        burn_rate: env("OPERANDI_CANDLE_BURN", 30.0),
        heat: env("OPERANDI_CANDLE_HEAT", 600.0),
        smoke: 0.05,
        ..FireSettings::default()
    });
    desc.temperature_dissipation = env("OPERANDI_CANDLE_COOLING", 4.0);
    desc.density_dissipation = 0.5;
    desc.vorticity = env("OPERANDI_CANDLE_VORTICITY", 0.3);
    desc.substeps = env("OPERANDI_CANDLE_SUBSTEPS", desc.substeps as f32) as u32;
    if std::env::var("OPERANDI_CANDLE_REFLECTION").is_ok() {
        desc.advection = crate::smoke::SmokeAdvection::Reflection;
    }
    // The wick: fuel vapour rising out of a 3 mm ball, hot enough to burn.
    let mut wick = SmokeSource::new(SmokeShape::Sphere { radius: 0.003 }, Pose::at(WICK));
    wick.fuel = env("OPERANDI_CANDLE_FUEL", 40.0);
    wick.temperature = 300.0;
    wick.density = 0.0;
    wick.velocity = [0.0, 0.05, 0.0];
    wick.start = 1;
    wick.end = 10_000;
    desc.sources.push(wick);
    let frames = 96;
    let mut setup = empty(probe_settings(frames));
    setup.smokes.push(desc);
    // The ball: from x = -0.08 to +0.08 at 0.6 m/s, 1.5 cm above the wick,
    // passing it at frame 60.
    setup
        .bodies
        .push(body(10, BodyKind::Kinematic, [-0.08, WICK[1] + 0.015, 0.0]));
    setup.colliders.push(collider(
        BodyId(10),
        ColliderShape::Sphere {
            radius: CANDLE_BALL,
        },
    ));
    let speed = env("OPERANDI_CANDLE_BALL_SPEED", 0.6);
    let poses = (1..=frames)
        .map(|f| {
            let x = (speed * (f - 60) as f32 / 24.0).clamp(-0.08, 0.08);
            Pose::at([x, WICK[1] + 0.015, 0.0])
        })
        .collect();
    setup.kinematic_tracks.push(KinematicTrack {
        body: BodyId(10),
        first_frame: 1,
        poses,
    });
    setup
}

/// The flame's height over the wick, its widest half width, how far its
/// middle leans along x, and the flame inside the ball against all of it.
pub(crate) fn flame_shape(smoke: &crate::smoke::SmokeFrame, ball: Vec3) -> [f32; 4] {
    use crate::smoke::SmokeChannel::Flame;
    let dx = smoke.voxel_size;
    let [nx, ny, nz] = smoke.dims;
    let centre = |i: u32, a: usize| smoke.origin[a] + (i as f32 + 0.5) * dx;
    let peak = smoke
        .flame
        .iter()
        .copied()
        .fold(0.0_f32, f32::max)
        .max(1e-9);
    let (mut top, mut half, mut lean, mut weight, mut inside, mut all) =
        (0.0_f32, 0.0_f32, 0.0, 0.0, 0.0, 0.0);
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                let f = smoke.value(Flame, [i, j, k]);
                if f <= 0.0 {
                    continue;
                }
                let p = [centre(i, 0), centre(j, 1), centre(k, 2)];
                all += f;
                let d: f32 = (0..3).map(|a| (p[a] - ball[a]).powi(2)).sum::<f32>().sqrt();
                if d < CANDLE_BALL {
                    inside += f;
                }
                if f > 0.1 * peak {
                    top = top.max(p[1] - WICK[1]);
                    half = half.max(p[0].hypot(p[2]));
                    lean += f * p[0];
                    weight += f;
                }
            }
        }
    }
    [top, half, lean / weight.max(1e-9), inside / all.max(1e-9)]
}

/// Fixed flame levels whose reach above the wick is logged, to tell a
/// flame whose peak jumps from one whose shape does.
pub(crate) const FLAME_LEVELS: [f32; 3] = [0.3, 1.0, 3.0];

/// The highest flame value and its height over the wick, and how high
/// above the wick the flame reaches past each of [`FLAME_LEVELS`].
pub(crate) fn flame_peak(smoke: &crate::smoke::SmokeFrame) -> (f32, f32, [f32; 3]) {
    use crate::smoke::SmokeChannel::Flame;
    let [nx, ny, nz] = smoke.dims;
    let y_of = |j: u32| smoke.origin[1] + (j as f32 + 0.5) * smoke.voxel_size - WICK[1];
    let (mut peak, mut peak_y, mut reach) = (0.0_f32, 0.0, [0.0_f32; 3]);
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                let f = smoke.value(Flame, [i, j, k]);
                if f > peak {
                    (peak, peak_y) = (f, y_of(j));
                }
                for (r, level) in reach.iter_mut().zip(FLAME_LEVELS) {
                    if f > level {
                        *r = r.max(y_of(j));
                    }
                }
            }
        }
    }
    (peak, peak_y, reach)
}

#[test]
#[ignore = "a showcase scene, run by hand"]
pub(crate) fn candle_probe() {
    let setup = candle_setup();
    println!(
        "candle: voxel {} mm, {:?}",
        setup.smokes[0].voxel_size * 1000.0,
        setup.smokes[0].fire
    );
    dump_setup("candle", &setup);
    let mut sim = Simulation::new(setup).unwrap();
    let mut last = std::time::Instant::now();
    let seconds = run(&mut sim, |frame, state| {
        let smoke = &state.smokes[0];
        let ball = state.bodies[0].pose.position;
        dump_smoke("candle", frame, smoke);
        dump_bodies("candle", frame, &state.bodies);
        let [top, half, lean, inside] = flame_shape(smoke, ball);
        let (peak, peak_y, fixed) = flame_peak(smoke);
        let fixed: Vec<String> = fixed
            .iter()
            .map(|h| format!("{:3.0}", h * 1000.0))
            .collect();
        println!(
            "frame {frame:3}: peak {peak:6.2} at {:4.1} mm, tall at levels {FLAME_LEVELS:?}: [{}] mm",
            peak_y * 1000.0,
            fixed.join(" ")
        );
        println!(
            "frame {frame:3}: flame {:4.1} mm tall, {:4.1} mm wide, leans {:5.1} mm, \
             {:4.1} % inside the ball at x {:6.3}, {:.1} s",
            top * 1000.0,
            2000.0 * half,
            lean * 1000.0,
            inside * 100.0,
            ball[0],
            last.elapsed().as_secs_f32()
        );
        last = std::time::Instant::now();
    });
    println!("{seconds:.0} s");
}

// ---------------------------------------------------------------- flag

/// A flag in the wind: 1.5 x 1 m of cloth held along its pole edge. In a
/// steady wind a real flag flaps in waves that run to its free end, harder
/// the stronger the wind; in a gale its free corners fray and tear.
#[test]
#[ignore = "a showcase scene, run by hand"]
pub(crate) fn flag_probe() {
    let winds = std::env::var("OPERANDI_FLAG_WINDS").unwrap_or("5 15 30".into());
    for wind in winds.split(' ').filter_map(|w| w.parse::<f32>().ok()) {
        let mut setup = empty(probe_settings(72));
        let spacing = env("OPERANDI_FLAG_SPACING", 0.04);
        let (nx, ny) = ((1.5 / spacing) as usize + 1, (1.0 / spacing) as usize + 1);
        // The grid in the XZ plane turned upright: z becomes y.
        let (points, triangles) = grid(nx, ny, [0.0, 0.0, 0.0], spacing);
        let points = points
            .into_iter()
            .map(|p| [p[0], 1.0 + p[2], 0.001 * p[0]])
            .collect();
        let mut cloth = ClothDesc::new(ClothId(1), points, triangles);
        cloth.pinned = (0..ny).map(|k| (k * nx) as u32).collect();
        cloth.mass_per_area = 0.15;
        if std::env::var("OPERANDI_FLAG_VBD").is_ok() {
            cloth.solver = ClothSolver::VBD;
        }
        cloth.substeps = env("OPERANDI_FLAG_SUBSTEPS", cloth.substeps as f32) as u32;
        cloth.stretch_compliance = env("OPERANDI_FLAG_STRETCH", 1.0e-4);
        cloth.values = vec![(
            crate::values::BREAK_STRETCH.into(),
            env("OPERANDI_FLAG_TEAR", 0.1),
        )];
        setup.cloths.push(cloth);
        let half = std::f32::consts::FRAC_1_SQRT_2;
        let gust = |kind, strength| ForceDesc {
            id: ForceId(1),
            by_value: None,
            kind,
            frame: Pose {
                position: [0.0; 3],
                rotation: [0.0, 0.0, -half, half],
            },
            strength,
            per_mass: true,
            falloff: None,
            bodies: None,
            track: None,
            surface: None,
        };
        setup
            .forces
            .push(gust(ForceKind::Wind { speed: wind }, 2.0));
        let mut noise = gust(
            ForceKind::Turbulence {
                frequency: 1.0,
                octaves: 2,
                seed: 3,
                speed: wind,
            },
            0.2 * wind,
        );
        noise.id = ForceId(2);
        setup.forces.push(noise);
        println!("flag in {wind} m/s wind: {} points", nx * ny);
        let mut sim = Simulation::new(setup).unwrap();
        // The free edge's sideways swing, and how far the flag reaches
        // downwind, over the second half.
        let (mut swing, mut reach, mut torn, mut first_tear) = (Vec::new(), 0.0_f32, 0, None);
        let mut stretch = 0.0_f32;
        let free: Vec<usize> = (0..ny).map(|k| k * nx + nx - 1).collect();
        let scene = format!("flag_{wind}");
        let seconds = run(&mut sim, |frame, state| {
            let c = &state.cloths[0];
            dump_points(&scene, frame, &c.positions);
            torn = c.torn.len();
            // The most any grid edge is stretched.
            for k in 0..ny {
                for i in 0..nx {
                    let a = c.positions[k * nx + i];
                    for b in [
                        (i + 1 < nx).then(|| k * nx + i + 1),
                        (k + 1 < ny).then(|| (k + 1) * nx + i),
                    ]
                    .into_iter()
                    .flatten()
                    {
                        let b = c.positions[b];
                        let l = (0..3).map(|x| (a[x] - b[x]).powi(2)).sum::<f32>().sqrt();
                        if l < 2.0 * spacing {
                            stretch = stretch.max(l / spacing - 1.0);
                        }
                    }
                }
            }
            if torn > 0 && first_tear.is_none() {
                first_tear = Some(frame);
            }
            if frame > 36 {
                let z = free.iter().map(|&i| c.positions[i][2]).sum::<f32>() / ny as f32;
                swing.push(z);
                reach = reach.max(free.iter().map(|&i| c.positions[i][0]).sum::<f32>() / ny as f32);
            }
        });
        let mean = swing.iter().sum::<f32>() / swing.len() as f32;
        let spread =
            (swing.iter().map(|z| (z - mean).powi(2)).sum::<f32>() / swing.len() as f32).sqrt();
        let flips = swing
            .windows(2)
            .filter(|w| (w[0] - mean) * (w[1] - mean) < 0.0)
            .count();
        println!(
            "  free edge swings {:.0} mm (rms), crosses the middle {flips} times in 1.5 s, \
             reaches {:.2} m downwind; {torn} springs torn, the first at frame {first_tear:?}; \
             edges stretched up to {:.0} %; {seconds:.1} s",
            spread * 1000.0,
            reach,
            stretch * 100.0
        );
    }
}

// ---------------------------------------------------------------- buoyancy

/// Four 10 cm cubes of 300, 600, 900 and 1200 kg/m³ dropped into a tank
/// of water. Archimedes: each floats with its density's share of itself
/// under water (3, 6 and 9 cm), the heaviest sinks.
#[test]
#[ignore = "a showcase scene, run by hand"]
pub(crate) fn buoyancy_probe() {
    let voxel = env("OPERANDI_TANK_VOXEL", 0.015);
    let depth = 0.2;
    let mut desc = FlipDesc::new(FlipId(50), [-0.3, 0.0, -0.2], [0.3, 0.45, 0.2], voxel);
    desc.transfer = FlipTransfer::Apic;
    desc.push_bodies = true;
    desc.fills.push(FlipFill {
        shape: FlipShape::Box {
            half_extents: [0.3, 0.5 * depth, 0.2],
        },
        frame: Pose::at([0.0, 0.5 * depth, 0.0]),
        velocity: [0.0; 3],
    });
    let mut setup = empty(probe_settings(96));
    setup.flips.push(desc);
    if env("OPERANDI_TANK_GROUND", 1.0) > 0.0 {
        let (ground, ground_collider) = ground();
        setup.bodies.push(ground);
        setup.colliders.push(ground_collider);
    }
    let densities = [300.0, 600.0, 900.0, 1200.0];
    let cubes = env("OPERANDI_TANK_CUBES", 4.0) as usize;
    for (n, density) in densities.into_iter().enumerate().take(cubes) {
        let id = 10 + n as u64;
        let x = -0.21 + 0.14 * n as f32;
        setup
            .bodies
            .push(dynamic(id, [x, depth + 0.1, 0.0], density));
        setup.colliders.push(collider(
            BodyId(id),
            ColliderShape::Box {
                half_extents: [0.05; 3],
            },
        ));
    }
    println!("buoyancy: voxel {} mm", voxel * 1000.0);
    let mut sim = Simulation::new(setup).unwrap();
    let mut settled = [0.0_f32; 4];
    let mut last = std::time::Instant::now();
    let seconds = run(&mut sim, |frame, state| {
        dump_bodies("tank", frame, &state.bodies);
        dump_points("tank", frame, &state.flips[0].positions);
        let water = &state.flips[0].positions;
        // The water level away from the cubes: the median height of the
        // top particles in each column there.
        let level = water_level(water, voxel);
        let drafts: Vec<f32> = (state.bodies.iter())
            .filter(|b| b.id.0 >= 10)
            .map(|b| level - (b.pose.position[1] - 0.05))
            .collect();
        if frame > 72 {
            for (s, d) in settled.iter_mut().zip(&drafts) {
                *s += d / 24.0;
            }
        }
        let shown: Vec<String> = drafts
            .iter()
            .map(|d| format!("{:5.1}", d * 100.0))
            .collect();
        println!(
            "frame {frame:3}: {} particles, level {:.3} m, cubes under water cm [{}], {:.1} s",
            water.len(),
            level,
            shown.join(" "),
            last.elapsed().as_secs_f32()
        );
        last = std::time::Instant::now();
    });
    for (d, s) in densities.iter().zip(settled).take(cubes) {
        println!(
            "  {d} kg/m³: {:.1} cm under water (Archimedes {:.1})",
            s * 100.0,
            (d / 100.0_f32).min(10.0)
        );
    }
    println!("{seconds:.0} s");
}

/// The water's surface height away from the cubes (|z| > 0.12): the
/// median over columns a voxel wide of each column's highest particle.
pub(crate) fn water_level(water: &[Vec3], voxel: f32) -> f32 {
    let mut tops = std::collections::HashMap::new();
    for p in water.iter().filter(|p| p[2].abs() > 0.12) {
        let key = ((p[0] / voxel).floor() as i32, (p[2] / voxel).floor() as i32);
        let top = tops.entry(key).or_insert(0.0_f32);
        *top = top.max(p[1]);
    }
    let mut tops: Vec<f32> = tops.into_values().collect();
    tops.sort_by(f32::total_cmp);
    tops.get(tops.len() / 2).copied().unwrap_or(0.0)
}

// ---------------------------------------------------------------- ball pit

/// A ball pit: 2000 balls of 6 cm poured into a 1 m box and a heavy
/// cube dropped in after them. It should settle still, keep every ball in the box,
/// and the cube should sink in part of the way.
#[test]
#[ignore = "a showcase scene, run by hand"]
pub(crate) fn ball_pit_probe() {
    let mut setup = empty(probe_settings(120));
    let (ground, ground_collider) = ground();
    setup.bodies.push(ground);
    setup.colliders.push(ground_collider);
    for (n, (at, half)) in [
        ([0.52, 0.3, 0.0], [0.02, 0.3, 0.54]),
        ([-0.52, 0.3, 0.0], [0.02, 0.3, 0.54]),
        ([0.0, 0.3, 0.52], [0.54, 0.3, 0.02]),
        ([0.0, 0.3, -0.52], [0.54, 0.3, 0.02]),
    ]
    .into_iter()
    .enumerate()
    {
        let id = 2 + n as u64;
        setup.bodies.push(body(id, BodyKind::Static, at));
        setup.colliders.push(collider(
            BodyId(id),
            ColliderShape::Box { half_extents: half },
        ));
    }
    let count = env("OPERANDI_PIT_BALLS", 2000.0) as usize;
    let r = 0.03;
    for n in 0..count {
        let (i, k, layer) = (n % 14, (n / 14) % 14, n / 196);
        let jitter = 0.004 * ((n * 7919 % 13) as f32 / 13.0 - 0.5);
        let at = [
            -0.455 + i as f32 * 0.07 + jitter,
            0.1 + layer as f32 * 0.07,
            -0.455 + k as f32 * 0.07,
        ];
        let id = 100 + n as u64;
        setup.bodies.push(dynamic(id, at, 100.0));
        setup
            .colliders
            .push(collider(BodyId(id), ColliderShape::Sphere { radius: r }));
    }
    // The cube: 20 cm, 3000 kg/m³, dropped from 2.5 m: it lands as the
    // last balls do.
    setup.bodies.push(dynamic(10, [0.0, 2.5, 0.0], 3000.0));
    setup.colliders.push(collider(
        BodyId(10),
        ColliderShape::Box {
            half_extents: [0.1; 3],
        },
    ));
    println!("ball pit: {count} balls, {:?}", setup.settings.method);
    dump_setup("ball_pit", &setup);
    let mut sim = Simulation::new(setup).unwrap();
    let mut last = std::time::Instant::now();
    let mut worst = 0.0_f32;
    let seconds = run(&mut sim, |frame, state| {
        dump_bodies("ball_pit", frame, &state.bodies);
        let balls = &state.bodies[6..];
        let speed = |b: &BodyState| b.velocity.linear.iter().map(|v| v * v).sum::<f32>().sqrt();
        let fastest = balls.iter().map(speed).fold(0.0, f32::max);
        let out = balls
            .iter()
            .filter(|b| {
                let p = b.pose.position;
                p[0].abs() > 0.5 || p[2].abs() > 0.5 || p[1] < 0.0
            })
            .count();
        let top = balls.iter().map(|b| b.pose.position[1]).fold(0.0, f32::max);
        let asleep = balls.iter().filter(|b| b.asleep).count();
        let cube = state.bodies[5].pose.position[1];
        let ms = last.elapsed().as_secs_f32() * 1000.0;
        worst = worst.max(ms);
        println!(
            "frame {frame:3}: fastest ball {fastest:5.2} m/s, {out} out of the box, top {top:.3} m, \
             {asleep} asleep, cube at {cube:.3} m, {ms:.0} ms"
        );
        last = std::time::Instant::now();
    });
    println!("{seconds:.1} s, slowest frame {worst:.0} ms");
}

// ---------------------------------------------------------------- snowball

/// A snowball thrown at a wall: a 10 cm ball of snow at 6 m/s. Real snow
/// squashes flat where it hits, part of it sticks to the wall and the rest
/// breaks into a few clumps and powder that fall away.
#[test]
#[ignore = "a showcase scene, run by hand"]
pub(crate) fn snowball_probe() {
    let mut setup = empty(probe_settings(36));
    let spacing = env("OPERANDI_SNOW_SPACING", 0.004);
    let (ground, ground_collider) = ground();
    setup.bodies.push(ground);
    setup.colliders.push(ground_collider);
    // The wall: its face at x = 0.3.
    setup
        .bodies
        .push(body(2, BodyKind::Static, [0.4, 0.5, 0.0]));
    setup.colliders.push(collider(
        BodyId(2),
        ColliderShape::Box {
            half_extents: [0.1, 0.5, 0.5],
        },
    ));
    let radius = 0.05;
    let centre = [0.0, 0.4, 0.0];
    let n = (radius / spacing) as i32;
    let mut points = Vec::new();
    for i in -n..=n {
        for j in -n..=n {
            for k in -n..=n {
                let p = [i as f32 * spacing, j as f32 * spacing, k as f32 * spacing];
                if p.iter().map(|v| v * v).sum::<f32>() < radius * radius {
                    points.push([centre[0] + p[0], centre[1] + p[1], centre[2] + p[2]]);
                }
            }
        }
    }
    let material = MpmMaterial::Snow {
        critical_compression: env("OPERANDI_SNOW_COMPRESSION", 0.025),
        critical_stretch: env("OPERANDI_SNOW_STRETCH", 0.0075),
        hardening: 10.0,
    };
    let mut desc = MpmDesc::new(
        MpmId(50),
        material,
        MpmSource::Points { points },
        spacing,
        [-0.1, 0.0, -0.3],
        [0.45, 0.7, 0.3],
    );
    desc.initial_velocity = [env("OPERANDI_SNOW_SPEED", 6.0), 0.0, 0.0];
    let count = match &desc.source {
        MpmSource::Points { points } => points.len(),
        _ => 0,
    };
    setup.mpms.push(desc);
    println!("snowball: {count} points");
    let mut sim = Simulation::new(setup).unwrap();
    let mut last = std::time::Instant::now();
    let seconds = run(&mut sim, |frame, state| {
        let snow = &state.mpms[0].positions;
        dump_points("snowball", frame, snow);
        let on_wall = snow
            .iter()
            .filter(|p| p[0] > 0.3 - 2.0 * spacing && p[1] > 0.05)
            .count();
        let on_ground = snow.iter().filter(|p| p[1] < 0.03).count();
        let clumps = clumps(snow, 1.5 * spacing, 20);
        println!(
            "frame {frame:3}: {:3.0} % on the wall, {:3.0} % on the ground, {} clumps of 20+ \
             points (biggest {:3.0} %), {:.1} s",
            100.0 * on_wall as f32 / count as f32,
            100.0 * on_ground as f32 / count as f32,
            clumps.len(),
            100.0 * clumps.first().copied().unwrap_or(0) as f32 / count as f32,
            last.elapsed().as_secs_f32()
        );
        last = std::time::Instant::now();
    });
    println!("{seconds:.0} s");
}

/// Groups of points chained by neighbours closer than `reach`, biggest
/// first, only those with at least `least` points.
pub(crate) fn clumps(points: &[Vec3], reach: f32, least: usize) -> Vec<usize> {
    let cell = |p: &Vec3| p.map(|v| (v / reach).floor() as i32);
    let mut grid: std::collections::HashMap<[i32; 3], Vec<usize>> = Default::default();
    for (i, p) in points.iter().enumerate() {
        grid.entry(cell(p)).or_default().push(i);
    }
    let mut seen = vec![false; points.len()];
    let mut sizes = Vec::new();
    for start in 0..points.len() {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let (mut stack, mut size) = (vec![start], 0);
        while let Some(i) = stack.pop() {
            size += 1;
            let c = cell(&points[i]);
            for d in 0..27 {
                let key = [c[0] + d % 3 - 1, c[1] + (d / 3) % 3 - 1, c[2] + d / 9 - 1];
                for &j in grid.get(&key).into_iter().flatten() {
                    let close = (0..3)
                        .map(|a| (points[i][a] - points[j][a]).powi(2))
                        .sum::<f32>()
                        < reach * reach;
                    if !seen[j] && close {
                        seen[j] = true;
                        stack.push(j);
                    }
                }
            }
        }
        if size >= least {
            sizes.push(size);
        }
    }
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    sizes
}

// ---------------------------------------------------------------- honey

/// Honey on toast: a 4 mm stream of honey (10 Pa·s) falls 8 cm onto a
/// slice of toast. A real stream this thick and slow buckles where it
/// lands and coils round and round into a little spiral pile.
#[test]
#[ignore = "a showcase scene, run by hand"]
pub(crate) fn honey_probe() {
    let voxel = env("OPERANDI_HONEY_VOXEL", 0.002);
    let frames = env("OPERANDI_PROBE_FRAMES", 72.0) as i32;
    let toast = 0.01;
    let height = env("OPERANDI_HONEY_HEIGHT", 0.08);
    let mut desc = FlipDesc::new(
        FlipId(50),
        [-0.04, 0.0, -0.04],
        [0.04, toast + height + 0.012, 0.04],
        voxel,
    );
    desc.transfer = FlipTransfer::Apic;
    desc.reseed = true;
    desc.viscosity = env("OPERANDI_HONEY_VISCOSITY", 10.0);
    desc.no_slip = true;
    desc.surface_tension = 0.07;
    let nozzle = 0.002;
    let speed = 0.1;
    let mut emitter = FlipEmitter::new(
        FlipEmitterShape::Box {
            half_extents: [nozzle; 3],
        },
        Pose::at([0.0, toast + height, 0.0]),
    );
    emitter.rate = 4.0 * nozzle * nozzle * speed;
    emitter.velocity = [0.0, -speed, 0.0];
    desc.emitters.push(emitter);
    let mut setup = empty(probe_settings(frames));
    setup.flips.push(desc);
    setup
        .bodies
        .push(body(10, BodyKind::Static, [0.0, 0.5 * toast, 0.0]));
    setup.colliders.push(collider(
        BodyId(10),
        ColliderShape::Box {
            half_extents: [0.035, 0.5 * toast, 0.035],
        },
    ));
    println!(
        "honey: voxel {} mm, {} Pa·s, falls {} mm",
        voxel * 1000.0,
        setup.flips[0].viscosity,
        height * 1000.0
    );
    let mut sim = Simulation::new(setup).unwrap();
    // Where the stream meets the pile: the middle of the liquid in a thin
    // slab a little above the toast's honey, as an angle round the axis.
    let (mut turns, mut last_angle, mut last) = (0.0_f32, None, std::time::Instant::now());
    let seconds = run(&mut sim, |frame, state| {
        let honey = &state.flips[0].positions;
        dump_points("honey", frame, honey);
        let pile = column_tops(honey.iter().filter(|p| p[1] < toast + 0.02), voxel);
        let slab: Vec<&Vec3> = honey
            .iter()
            .filter(|p| (pile + 0.004..pile + 0.008).contains(&p[1]))
            .collect();
        let n = slab.len().max(1) as f32;
        let (x, z) = (
            slab.iter().map(|p| p[0]).sum::<f32>() / n,
            slab.iter().map(|p| p[2]).sum::<f32>() / n,
        );
        let off = x.hypot(z);
        let angle = z.atan2(x);
        if off > 0.5 * voxel {
            if let Some(a) = last_angle {
                let mut d: f32 = angle - a;
                d = (d + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
                    - std::f32::consts::PI;
                turns += d / std::f32::consts::TAU;
            }
            last_angle = Some(angle);
        }
        let spread = honey
            .iter()
            .filter(|p| p[1] < toast + 0.01)
            .map(|p| p[0].hypot(p[2]))
            .fold(0.0_f32, f32::max);
        println!(
            "frame {frame:3}: {} particles, pile {:4.1} mm, stream lands {:4.1} mm off the axis, \
             {turns:5.2} turns so far, pool {:4.1} mm wide, {:.1} s",
            honey.len(),
            (pile - toast) * 1000.0,
            off * 1000.0,
            spread * 2000.0,
            last.elapsed().as_secs_f32()
        );
        last = std::time::Instant::now();
    });
    println!("{seconds:.0} s");
}

/// The median over columns `spacing` wide of the highest point in each.
pub(crate) fn column_tops<'a>(points: impl Iterator<Item = &'a Vec3>, spacing: f32) -> f32 {
    let mut tops = std::collections::HashMap::new();
    for p in points {
        let key = (
            (p[0] / spacing).floor() as i32,
            (p[2] / spacing).floor() as i32,
        );
        let top = tops.entry(key).or_insert(0.0_f32);
        *top = top.max(p[1]);
    }
    let mut tops: Vec<f32> = tops.into_values().collect();
    tops.sort_by(f32::total_cmp);
    tops.get(tops.len() / 2).copied().unwrap_or(0.0)
}

// ---------------------------------------------------------------- duck

/// A rubber duck in a wave tank: a paddle at one end makes 1 Hz waves in
/// 15 cm of water; a light duck floats in the middle. A real duck rides
/// up and down with the waves, rocks, stays upright and drifts slowly
/// along with them.
#[test]
#[ignore = "a showcase scene, run by hand"]
pub(crate) fn duck_probe() {
    let voxel = env("OPERANDI_DUCK_VOXEL", 0.015);
    let frames = 120;
    let depth = 0.15;
    let mut desc = FlipDesc::new(FlipId(50), [-0.6, 0.0, -0.2], [0.6, 0.35, 0.2], voxel);
    desc.transfer = FlipTransfer::Apic;
    desc.push_bodies = true;
    desc.fills.push(FlipFill {
        shape: FlipShape::Box {
            half_extents: [0.55, 0.5 * depth, 0.2],
        },
        frame: Pose::at([0.05, 0.5 * depth, 0.0]),
        velocity: [0.0; 3],
    });
    let mut setup = empty(probe_settings(frames));
    setup.flips.push(desc);
    let (ground, ground_collider) = ground();
    setup.bodies.push(ground);
    setup.colliders.push(ground_collider);
    // The paddle: a board at the -x end swinging 4 cm back and forth.
    let poses: Vec<Pose> = (1..=frames)
        .map(|f| {
            let t = (f - 1) as f32 / 24.0;
            Pose::at([-0.5 + 0.04 * (std::f32::consts::TAU * t).sin(), 0.15, 0.0])
        })
        .collect();
    setup
        .bodies
        .push(body(5, BodyKind::Kinematic, poses[0].position));
    setup.colliders.push(collider(
        BodyId(5),
        ColliderShape::Box {
            half_extents: [0.02, 0.15, 0.2],
        },
    ));
    setup.kinematic_tracks.push(KinematicTrack {
        body: BodyId(5),
        first_frame: 1,
        poses,
    });
    // The duck: an egg-shaped body 10 cm long and a round head, one hull,
    // 150 kg/m³ (hollow rubber).
    let mut hull = Vec::new();
    for s in 0..16 {
        let (sin, cos) = (s as f32 / 16.0 * std::f32::consts::TAU).sin_cos();
        for (y, r) in [(-0.02, 0.04), (0.0, 0.045), (0.02, 0.035)] {
            hull.push([r * cos * 1.1, y, r * sin * 0.9]);
        }
        hull.push([0.03 + 0.02 * cos, 0.05 + 0.02 * sin, 0.0]);
    }
    let mut duck = dynamic(
        10,
        [0.1, depth + 0.02, 0.0],
        env("OPERANDI_DUCK_DENSITY", 150.0),
    );
    duck.may_sleep = false;
    setup.bodies.push(duck);
    setup.colliders.push(collider(
        BodyId(10),
        ColliderShape::ConvexHull { points: hull },
    ));
    println!("duck: voxel {} mm", voxel * 1000.0);
    let mut sim = Simulation::new(setup).unwrap();
    let (mut low, mut high, mut tilt_max) = (f32::MAX, f32::MIN, 0.0_f32);
    let mut last = std::time::Instant::now();
    let seconds = run(&mut sim, |frame, state| {
        let water = &state.flips[0].positions;
        dump_points("duck", frame, water);
        dump_bodies("duck", frame, &state.bodies);
        let duck = state.bodies.iter().find(|b| b.id == BodyId(10)).unwrap();
        let p = duck.pose.position;
        let q = duck.pose.rotation;
        // The duck's up axis against the world's: 1 - 2(x² + z²).
        let up = 1.0 - 2.0 * (q[0] * q[0] + q[2] * q[2]);
        let tilt = up.clamp(-1.0, 1.0).acos().to_degrees();
        // The water's surface at the duck, from the particles beside it.
        let near: Vec<&Vec3> = water
            .iter()
            .filter(|w| (w[0] - p[0]).abs() < 0.08 && (w[2] - p[2]).abs() > 0.08)
            .collect();
        let surface = column_tops(near.into_iter(), voxel);
        if frame > 48 {
            low = low.min(p[1]);
            high = high.max(p[1]);
            tilt_max = tilt_max.max(tilt);
        }
        println!(
            "frame {frame:3}: {} particles, water at duck {:5.1} mm, duck at {:5.1} mm (x {:6.3}), \
             tilted {tilt:4.1}°, {:.1} s",
            water.len(),
            surface * 1000.0,
            p[1] * 1000.0,
            p[0],
            last.elapsed().as_secs_f32()
        );
        last = std::time::Instant::now();
    });
    println!(
        "after frame 48: duck rose and fell {:.1} mm, tilted up to {tilt_max:.1}°; {seconds:.0} s",
        (high - low) * 1000.0
    );
}
