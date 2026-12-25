//! Showcase probes, round four: Leo's ideas of 25 December. Each is a
//! headless scene run by hand (`--ignored <name> --nocapture`) that prints
//! what a viewer would judge and, with `OPERANDI_PROBE_OUT`, dumps frames
//! for the Cycles renders. They look for weak spots; they assert nothing.

use crate::cloth::{ClothDesc, ClothId};
use crate::flip::{FlipDesc, FlipFill, FlipId, FlipShape, FlipSource};
use crate::particles::{
    EmitterDesc, EmitterId, EmitterSource, ParticleSystemDesc, ParticleSystemId,
};
use crate::rules::{RuleDesc, RuleTarget};
use crate::showcase_probes::*;
use crate::smoke::{FireSettings, SmokeDesc, SmokeFrom, SmokeShape, SmokeSource};
use crate::test_scenes::*;
use crate::whitewater::{WhitewaterDesc, WhitewaterFrame, WhitewaterId, WhitewaterKind};
use crate::*;

fn rule(name: &str, target: RuleTarget, when: &str, set: &str, to: &str) -> RuleDesc {
    RuleDesc {
        name: name.into(),
        target,
        when: when.into(),
        set: set.into(),
        to: to.into(),
        points: Vec::new(),
        fields: Vec::new(),
        every_substep: false,
    }
}

fn force(id: u64, kind: ForceKind, strength: f32) -> ForceDesc {
    ForceDesc {
        by_value: None,
        id: ForceId(id),
        kind,
        frame: Pose::IDENTITY,
        strength,
        per_mass: true,
        falloff: None,
        bodies: None,
        track: None,
        surface: None,
    }
}

fn mean(v: impl Iterator<Item = f32>) -> f32 {
    let (s, n) = v.fold((0.0, 0), |(s, n), x| (s + x, n + 1));
    if n == 0 { 0.0 } else { s / n as f32 }
}

fn percentile(mut v: Vec<f32>, p: usize) -> f32 {
    if v.is_empty() {
        return 0.0;
    }
    v.sort_by(f32::total_cmp);
    v[(v.len() - 1) * p / 100]
}

fn count(w: &WhitewaterFrame, kind: WhitewaterKind) -> usize {
    w.kinds.iter().filter(|k| **k == kind).count()
}

fn heights(w: &WhitewaterFrame, kind: WhitewaterKind) -> Vec<f32> {
    w.positions
        .iter()
        .zip(&w.kinds)
        .filter(|(_, k)| **k == kind)
        .map(|(p, _)| p[1])
        .collect()
}

fn dump_white(scene: &str, frame: i32, w: &WhitewaterFrame) {
    for (kind, name) in [
        (WhitewaterKind::Spray, "spray"),
        (WhitewaterKind::Foam, "foam"),
        (WhitewaterKind::Bubble, "bubble"),
    ] {
        let p: Vec<Vec3> = w
            .positions
            .iter()
            .zip(&w.kinds)
            .filter(|(_, k)| **k == kind)
            .map(|(p, _)| *p)
            .collect();
        dump_points(&format!("{scene}_{name}"), frame, &p);
    }
}

/// An open-topped cylinder with a floor, normals facing in: a glass or a
/// basin as a static mesh collider.
fn cup(radius: f32, bottom: f32, top: f32, sides: u32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let mut points = vec![[0.0, bottom, 0.0]];
    for s in 0..sides {
        let a = s as f32 / sides as f32 * std::f32::consts::TAU;
        points.push([radius * a.cos(), bottom, radius * a.sin()]);
        points.push([radius * a.cos(), top, radius * a.sin()]);
    }
    let mut triangles = Vec::new();
    for s in 0..sides {
        let (a, b) = (1 + 2 * s, 1 + 2 * ((s + 1) % sides));
        triangles.push([0, b, a]);
        triangles.push([a, b, a + 1]);
        triangles.push([b, b + 1, a + 1]);
    }
    (points, triangles)
}

// ------------------------------------------------------------ two liquids

/// A tank half full: the left half blue, the right half red, one liquid
/// told apart by a value. A force (or, with OPERANDI_TWO_RULE, a rule
/// writing velocity) pushes only the blue half up, so it should rise
/// through the red and lie on top, the red sinking under it.
#[test]
#[ignore = "a showcase scene, run by hand"]
fn two_liquids_probe() {
    let frames = env("OPERANDI_PROBE_FRAMES", 72.0) as i32;
    let mut setup = empty(probe_settings(frames));
    let voxel = env("OPERANDI_TWO_VOXEL", 0.006);
    let mut liquid = FlipDesc::new(FlipId(70), [-0.15, 0.0, -0.06], [0.15, 0.2, 0.06], voxel);
    liquid.fills.push(FlipFill {
        shape: FlipShape::Box {
            half_extents: [0.15, 0.05, 0.06],
        },
        frame: Pose::at([0.0, 0.05, 0.0]),
        velocity: [0.0; 3],
    });
    liquid.values = vec![("blue".into(), 0.0)];
    setup.flips.push(liquid);
    setup.rules.push(rule(
        "mark",
        RuleTarget::Liquid(FlipId(70)),
        "frame < 2",
        "blue",
        "@x < 0",
    ));
    let lift = env("OPERANDI_TWO_LIFT", 15.0);
    if std::env::var("OPERANDI_TWO_RULE").is_ok() {
        let to = format!("@vy + {lift} * dt");
        setup.rules.push(rule(
            "lift",
            RuleTarget::Liquid(FlipId(70)),
            "@blue > 0.5",
            "vy",
            &to,
        ));
    } else {
        let mut up = force(300, ForceKind::Directional, lift);
        up.by_value = Some("blue".into());
        setup.forces.push(up);
    }
    dump_setup("two_liquids", &setup);
    println!("two liquids: blue (x < 0) pushed up at {lift} m/s²");
    let mut sim = Simulation::new(setup).unwrap();
    let mut last = std::time::Instant::now();
    let seconds = run(&mut sim, |frame, state| {
        let f = &state.flips[0];
        let blue: Vec<bool> = (0..f.positions.len())
            .map(|i| f.values.value("blue", i) > 0.5)
            .collect();
        let pick = |b: bool| {
            f.positions
                .iter()
                .zip(&blue)
                .filter(move |(_, x)| **x == b)
                .map(|(p, _)| *p)
        };
        let (bp, rp): (Vec<Vec3>, Vec<Vec3>) = (pick(true).collect(), pick(false).collect());
        dump_points("two_liquids_blue", frame, &bp);
        dump_points("two_liquids_red", frame, &rp);
        // Above the middle height: the share of blue there (1 when blue lies on top).
        let mid = mean(f.positions.iter().map(|p| p[1]));
        let up_blue = bp.iter().filter(|p| p[1] > mid).count();
        let up_all = f.positions.iter().filter(|p| p[1] > mid).count().max(1);
        println!(
            "frame {frame:3}: {} blue, {} red; mean height blue {:5.1} mm, red {:5.1} mm; blue share of the top half {:4.0} %; blue mean x {:5.1} mm, {:.2} s",
            bp.len(),
            rp.len(),
            mean(bp.iter().map(|p| p[1])) * 1000.0,
            mean(rp.iter().map(|p| p[1])) * 1000.0,
            100.0 * up_blue as f32 / up_all as f32,
            mean(bp.iter().map(|p| p[0])) * 1000.0,
            last.elapsed().as_secs_f32()
        );
        last = std::time::Instant::now();
    });
    println!("{seconds:.0} s");
}

// ------------------------------------------------------------------ beer

/// Beer poured from 12 cm above into a 7 cm glass for 1.5 s, with
/// whitewater for the bubbles and foam. A real pour leaves a head: a
/// layer of foam a centimetre or more thick on top of the beer, lasting
/// well beyond the pour.
#[test]
#[ignore = "a showcase scene, run by hand"]
fn beer_probe() {
    let frames = env("OPERANDI_PROBE_FRAMES", 96.0) as i32;
    let mut setup = empty(probe_settings(frames));
    let (r, h) = (0.035, 0.15);
    let (points, triangles) = cup(r, 0.0, h, 32);
    setup.bodies.push(body(2, BodyKind::Static, [0.0; 3]));
    setup.colliders.push(collider(
        BodyId(2),
        ColliderShape::TriMesh { points, triangles },
    ));
    let voxel = env("OPERANDI_BEER_VOXEL", 0.003);
    let mut beer = FlipDesc::new(
        FlipId(70),
        [-0.045, -0.003, -0.045],
        [0.045, 0.28, 0.045],
        voxel,
    );
    beer.density = 1010.0;
    beer.surface_tension = 0.04;
    let mut tap = FlipSource::new(
        FlipShape::Sphere { radius: 0.006 },
        Pose::at([0.012, 0.26, 0.0]),
    );
    tap.velocity = [0.0, -1.0, 0.0];
    tap.start = 1;
    tap.end = env("OPERANDI_BEER_POUR", 36.0) as i32;
    beer.sources.push(tap);
    setup.flips.push(beer);
    setup.whitewaters.push(WhitewaterDesc {
        id: WhitewaterId(90),
        liquid: FlipId(70),
        trapped_air_rate: env("OPERANDI_BEER_AIR", 20000.0),
        wave_crest_rate: 2000.0,
        trapped_air_range: [0.5, 3.0],
        speed_range: [0.2, 1.5],
        foam_lifetime: [
            env("OPERANDI_BEER_FOAM_LIFE", 8.0),
            2.0 * env("OPERANDI_BEER_FOAM_LIFE", 8.0),
        ],
        ..WhitewaterDesc::default()
    });
    dump_setup("beer", &setup);
    println!(
        "beer: 12 mm stream at 1 m/s into a {:.0} mm glass",
        2000.0 * r
    );
    let mut sim = Simulation::new(setup).unwrap();
    let mut last = std::time::Instant::now();
    let seconds = run(&mut sim, |frame, state| {
        let f = &state.flips[0];
        let w = &state.whitewaters[0];
        dump_points("beer", frame, &f.positions);
        dump_white("beer", frame, w);
        let inside: Vec<f32> = f
            .positions
            .iter()
            .filter(|p| p[0].hypot(p[2]) < r)
            .map(|p| p[1])
            .collect();
        let surface = percentile(inside.clone(), 98);
        let foam = heights(w, WhitewaterKind::Foam);
        println!(
            "frame {frame:3}: beer {} particles, surface {:5.1} mm; {} bubbles, {} foam (10-90 % from {:5.1} to {:5.1} mm), {} spray, {:.2} s",
            f.positions.len(),
            surface * 1000.0,
            count(w, WhitewaterKind::Bubble),
            foam.len(),
            percentile(foam.clone(), 10) * 1000.0,
            percentile(foam, 90) * 1000.0,
            count(w, WhitewaterKind::Spray),
            last.elapsed().as_secs_f32()
        );
        last = std::time::Instant::now();
    });
    println!("{seconds:.0} s");
}

// -------------------------------------------------------------- waterfall

/// Water running off a 50 cm ledge into a pool, with whitewater. A real
/// fall throws a fine mist up from where it lands, rising well above the
/// pool and drifting.
#[test]
#[ignore = "a showcase scene, run by hand"]
fn waterfall_probe() {
    let frames = env("OPERANDI_PROBE_FRAMES", 72.0) as i32;
    let mut setup = empty(probe_settings(frames));
    setup
        .bodies
        .push(body(2, BodyKind::Static, [-0.2, 0.3, 0.0]));
    setup.colliders.push(collider(
        BodyId(2),
        ColliderShape::Box {
            half_extents: [0.1, 0.3, 0.15],
        },
    ));
    let voxel = env("OPERANDI_FALL_VOXEL", 0.01);
    let mut water = FlipDesc::new(FlipId(70), [-0.3, 0.0, -0.15], [0.4, 0.8, 0.15], voxel);
    water.fills.push(FlipFill {
        shape: FlipShape::Box {
            half_extents: [0.3, 0.04, 0.15],
        },
        frame: Pose::at([0.1, 0.04, 0.0]),
        velocity: [0.0; 3],
    });
    let mut river = FlipSource::new(
        FlipShape::Box {
            half_extents: [0.05, 0.02, 0.1],
        },
        Pose::at([-0.25, 0.62, 0.0]),
    );
    river.velocity = [1.0, 0.0, 0.0];
    water.sources.push(river);
    water.closed_walls = [true, false, true, false, true, true];
    setup.flips.push(water);
    setup.whitewaters.push(WhitewaterDesc {
        id: WhitewaterId(90),
        liquid: FlipId(70),
        trapped_air_rate: 2000.0,
        wave_crest_rate: env("OPERANDI_FALL_CREST", 4000.0),
        speed_range: [0.5, 3.0],
        spray_drag: env("OPERANDI_FALL_SPRAY_DRAG", 2.0),
        ..WhitewaterDesc::default()
    });
    dump_setup("waterfall", &setup);
    println!("waterfall: ledge top 60 cm, pool 8 cm deep");
    let mut sim = Simulation::new(setup).unwrap();
    let mut last = std::time::Instant::now();
    let seconds = run(&mut sim, |frame, state| {
        let f = &state.flips[0];
        let w = &state.whitewaters[0];
        dump_points("waterfall", frame, &f.positions);
        dump_white("waterfall", frame, w);
        let spray: Vec<Vec3> = w
            .positions
            .iter()
            .zip(&w.kinds)
            .filter(|(_, k)| **k == WhitewaterKind::Spray)
            .map(|(p, _)| *p)
            .collect();
        let above_pool: Vec<f32> = spray
            .iter()
            .filter(|p| p[0] > -0.05)
            .map(|p| p[1])
            .collect();
        println!(
            "frame {frame:3}: water {}, spray {} (90 % below {:5.1} cm, top {:5.1} cm, x from {:5.1} to {:5.1} cm), foam {}, bubbles {}, {:.2} s",
            f.positions.len(),
            spray.len(),
            percentile(above_pool.clone(), 90) * 100.0,
            percentile(above_pool, 100) * 100.0,
            percentile(spray.iter().map(|p| p[0]).collect(), 5) * 100.0,
            percentile(spray.iter().map(|p| p[0]).collect(), 95) * 100.0,
            count(w, WhitewaterKind::Foam),
            count(w, WhitewaterKind::Bubble),
            last.elapsed().as_secs_f32()
        );
        last = std::time::Instant::now();
    });
    println!("{seconds:.0} s");
}

// -------------------------------------------------------------------- gas

/// A cold layer of gas lying in a 60 cm trough, lit at its left end at
/// frame 12. The flame should run along the layer to the far end and burn
/// the gas up, leaving it behind as smoke and heat.
#[test]
#[ignore = "a showcase scene, run by hand"]
fn gas_probe() {
    let frames = env("OPERANDI_PROBE_FRAMES", 72.0) as i32;
    let mut setup = empty(probe_settings(frames));
    let voxel = env("OPERANDI_GAS_VOXEL", 0.006);
    let mut air = SmokeDesc::new(SmokeId(30), [-0.3, 0.0, -0.08], [0.3, 0.3, 0.08], voxel);
    air.fire = Some(FireSettings {
        burn_rate: env("OPERANDI_GAS_BURN", 8.0),
        heat: 500.0,
        smoke: 0.3,
        ..FireSettings::default()
    });
    let mut layer = SmokeSource::new(
        SmokeShape::Box {
            half_extents: [0.28, 0.02, 0.06],
        },
        Pose::at([0.0, 0.025, 0.0]),
    );
    layer.density = 0.0;
    layer.temperature = 0.0;
    layer.fuel = env("OPERANDI_GAS_FUEL", 20.0);
    layer.start = 1;
    layer.end = 3;
    air.sources.push(layer);
    let mut match_ = SmokeSource::new(
        SmokeShape::Sphere { radius: 0.01 },
        Pose::at([-0.27, 0.025, 0.0]),
    );
    match_.density = 0.0;
    match_.temperature = 900.0;
    match_.start = 12;
    match_.end = 15;
    air.sources.push(match_);
    setup.smokes.push(air);
    dump_setup("gas", &setup);
    println!("gas: fuel layer 4 cm thick, lit at the left end at frame 12");
    let mut sim = Simulation::new(setup).unwrap();
    let mut last = std::time::Instant::now();
    let seconds = run(&mut sim, |frame, state| {
        let s = &state.smokes[0];
        dump_smoke("gas", frame, s);
        let d = s.active_dims();
        let x_of = |i: usize| {
            s.origin[0] + (s.active_min[0] as usize + i % d[0] as usize) as f32 * s.voxel_size
        };
        let mut front = f32::MIN;
        for (i, v) in s.flame.iter().enumerate() {
            if *v > 0.05 {
                front = front.max(x_of(i));
            }
        }
        let fuel: f32 = s.fuel.iter().sum::<f32>() * s.voxel_size.powi(3) * 1.0e6;
        let hot = s.temperature.iter().cloned().fold(0.0, f32::max);
        println!(
            "frame {frame:3}: flame front {}, fuel left {fuel:7.1} cm³·units, hottest {hot:5.0} K, smoke top {:4.1} cm, {:.2} s",
            if front > f32::MIN {
                format!("{:5.1} cm", front * 100.0)
            } else {
                "  none ".into()
            },
            smoke_top(s, 0.05) * 100.0,
            last.elapsed().as_secs_f32()
        );
        last = std::time::Instant::now();
    });
    println!("{seconds:.0} s");
}

fn smoke_top(f: &SmokeFrame, trace: f32) -> f32 {
    let d = f.active_dims();
    let mut top = 0;
    for (i, v) in f.density.iter().enumerate() {
        if *v > trace {
            top = top.max(i / d[0] as usize % d[1] as usize);
        }
    }
    f.origin[1] + (f.active_min[1] as usize + top) as f32 * f.voxel_size
}

// ------------------------------------------------------------------- word

/// 5 × 7 letters, one string per row, `#` lit.
const GLYPHS: [(char, [&str; 7]); 8] = [
    (
        'O',
        [
            ".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###.",
        ],
    ),
    (
        'P',
        [
            "####.", "#...#", "#...#", "####.", "#....", "#....", "#....",
        ],
    ),
    (
        'E',
        [
            "#####", "#....", "#....", "####.", "#....", "#....", "#####",
        ],
    ),
    (
        'R',
        [
            "####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#",
        ],
    ),
    (
        'A',
        [
            ".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#",
        ],
    ),
    (
        'N',
        [
            "#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#", "#...#",
        ],
    ),
    (
        'D',
        [
            "####.", "#...#", "#...#", "#...#", "#...#", "#...#", "####.",
        ],
    ),
    (
        'I',
        [
            "#####", "..#..", "..#..", "..#..", "..#..", "..#..", "#####",
        ],
    ),
];

/// The lit cells of a word, centred on x = 0, bottom row at `y`.
fn word_cells(word: &str, cell: f32, y: f32) -> Vec<Vec3> {
    let width = word.len() as f32 * 6.0 * cell;
    let mut cells = Vec::new();
    for (k, c) in word.chars().enumerate() {
        let rows = GLYPHS.iter().find(|g| g.0 == c).unwrap().1;
        for (row, line) in rows.iter().enumerate() {
            for (col, ch) in line.chars().enumerate() {
                if ch == '#' {
                    let x = (k as f32 * 6.0 + col as f32) * cell - 0.5 * width;
                    cells.push([x, y + (6 - row) as f32 * cell, 0.0]);
                }
            }
        }
    }
    cells
}

/// "OPERANDI" in 4 mm grains, crumbling away from left to right over two
/// seconds. Each grain is held until its time comes, then falls; the
/// grains stir the air of a smoke domain and ride it (Flow), so the
/// falling sand should curl and billow like smoke rather than drop as a
/// sheet.
#[test]
#[ignore = "a showcase scene, run by hand"]
fn word_probe() {
    let frames = env("OPERANDI_PROBE_FRAMES", 96.0) as i32;
    let mut setup = empty(probe_settings(frames));
    let cell = 0.01;
    let cells = word_cells("OPERANDI", cell, 0.5);
    let mut grains = ParticleSystemDesc::new(ParticleSystemId(20));
    grains.radius = 0.001;
    grains.mass = 1.0e-5;
    grains.drag = env("OPERANDI_WORD_DRAG", 8.0);
    grains.collide = false;
    grains.max_particles = 100_000;
    let per = env("OPERANDI_WORD_PER_CELL", 30.0) as u32;
    for (k, c) in cells.iter().enumerate() {
        let mut e = EmitterDesc::new(EmitterId(k as u64 + 1), Pose::at(*c), 2, 2);
        e.source = EmitterSource::Box {
            half_extents: [0.45 * cell, 0.45 * cell, 0.002],
        };
        e.burst = per;
        e.rate = 0.0;
        e.speed = 0.0;
        e.lifetime = 100.0;
        grains.emitters.push(e);
        let _ = k;
    }
    setup.particles.push(grains);
    // Held until time > release: left end at 0.2 s, right end at 2.2 s,
    // a little ragged.
    let width = 8.0 * 6.0 * cell;
    let hold = format!(
        "time < 0.2 + 2.0 * (@x + {}) / {width} + 0.15 * rand()",
        0.5 * width
    );
    let target = RuleTarget::Particles(ParticleSystemId(20));
    for v in ["vx", "vy", "vz"] {
        let mut r = rule(&format!("hold {v}"), target.clone(), &hold, v, "0");
        r.every_substep = true;
        setup.rules.push(r);
    }
    let mut air = SmokeDesc::new(
        SmokeId(30),
        [-0.3, 0.0, -0.12],
        [0.3, 0.6, 0.12],
        env("OPERANDI_WORD_VOXEL", 0.008),
    );
    air.vorticity = env("OPERANDI_WORD_VORTICITY", 2.0);
    let mut stir = SmokeSource::new(SmokeShape::Sphere { radius: 0.01 }, Pose::IDENTITY);
    stir.from = Some(SmokeFrom::Particles {
        system: ParticleSystemId(20),
        radius: 0.004,
    });
    stir.density = 0.5;
    stir.temperature = 0.0;
    stir.inherit = env("OPERANDI_WORD_INHERIT", 0.6);
    air.sources.push(stir);
    setup.smokes.push(air);
    let mut flow = force(
        300,
        ForceKind::Flow {
            domain: SmokeId(30),
        },
        env("OPERANDI_WORD_FLOW", 6.0),
    );
    flow.per_mass = true;
    setup.forces.push(flow);
    let turb = env("OPERANDI_WORD_TURB", 10.0);
    if turb > 0.0 {
        // On the air, so the grains ride its eddies (Flow), as smoke would.
        let kind = ForceKind::Turbulence {
            frequency: 8.0,
            octaves: 2,
            seed: 3,
            speed: 0.3,
        };
        let mut t = force(301, kind, turb);
        t.bodies = Some(vec![BodyId(30)]);
        setup.forces.push(t);
    }
    dump_setup("word", &setup);
    println!(
        "word: {} cells, {} grains",
        cells.len(),
        cells.len() as u32 * per
    );
    let mut sim = Simulation::new(setup).unwrap();
    let mut last = std::time::Instant::now();
    let seconds = run(&mut sim, |frame, state| {
        let p = &state.particles[0];
        dump_points("word", frame, &p.positions);
        let falling: Vec<Vec3> = p
            .positions
            .iter()
            .zip(&p.velocities)
            .filter(|(_, v)| v[1].abs() > 0.01)
            .map(|(x, _)| *x)
            .collect();
        let fallen = p.positions.iter().filter(|x| x[1] < 0.45).count();
        // Below the word: how far grains have drifted sideways (z) and how fast they fall.
        let low: Vec<usize> = (0..p.positions.len())
            .filter(|&i| p.positions[i][1] < 0.4)
            .collect();
        let spread = percentile(low.iter().map(|&i| p.positions[i][2].abs()).collect(), 90);
        let fall = mean(low.iter().map(|&i| -p.velocities[i][1]));
        println!(
            "frame {frame:3}: {} grains, {} moving, {fallen} below the word, under 40 cm: 90 % within {:4.1} cm sideways, falling {:4.2} m/s, {:.2} s",
            p.positions.len(),
            falling.len(),
            spread * 100.0,
            fall,
            last.elapsed().as_secs_f32()
        );
        last = std::time::Instant::now();
    });
    println!("{seconds:.0} s");
}

// ------------------------------------------------------------- spray can

/// A spray can firing sideways for a second: fine droplets (particles)
/// and the propellant cloud (smoke). A real can makes a cone of mist
/// about 20 degrees wide, reaching 40-60 cm, the droplets slowing fast
/// and drifting with the cloud.
#[test]
#[ignore = "a showcase scene, run by hand"]
fn spray_can_probe() {
    let frames = env("OPERANDI_PROBE_FRAMES", 48.0) as i32;
    let mut setup = empty(probe_settings(frames));
    let nozzle = [-0.3, 0.2, 0.0];
    // The emitter's axis is its frame's +Y: turn it to +X.
    let side = Pose {
        position: nozzle,
        rotation: [
            0.0,
            0.0,
            -std::f32::consts::FRAC_1_SQRT_2,
            std::f32::consts::FRAC_1_SQRT_2,
        ],
    };
    let mut drops = ParticleSystemDesc::new(ParticleSystemId(20));
    drops.radius = 0.0002;
    drops.mass = 3.0e-8;
    drops.drag = env("OPERANDI_SPRAY_DRAG", 20.0);
    drops.collide = false;
    drops.max_particles = 400_000;
    let mut e = EmitterDesc::new(EmitterId(1), side, 1, 24);
    e.source = EmitterSource::Point;
    e.rate = env("OPERANDI_SPRAY_RATE", 20000.0);
    e.speed = 12.0;
    e.speed_random = 0.3;
    e.spread = 0.17;
    e.lifetime = 2.0;
    drops.emitters.push(e);
    setup.particles.push(drops);
    let mut air = SmokeDesc::new(
        SmokeId(30),
        [-0.35, 0.0, -0.15],
        [0.45, 0.4, 0.15],
        env("OPERANDI_SPRAY_VOXEL", 0.006),
    );
    let mut jet = SmokeSource::new(SmokeShape::Sphere { radius: 0.004 }, Pose::at(nozzle));
    jet.density = 20.0;
    jet.temperature = 0.0;
    jet.velocity = [8.0, 0.0, 0.0];
    jet.start = 1;
    jet.end = 24;
    air.sources.push(jet);
    let mut mist = SmokeSource::new(SmokeShape::Sphere { radius: 0.01 }, Pose::IDENTITY);
    mist.from = Some(SmokeFrom::Particles {
        system: ParticleSystemId(20),
        radius: 0.003,
    });
    mist.density = 0.5;
    mist.temperature = 0.0;
    mist.inherit = 0.3;
    air.sources.push(mist);
    setup.smokes.push(air);
    setup.forces.push(force(
        300,
        ForceKind::Flow {
            domain: SmokeId(30),
        },
        env("OPERANDI_SPRAY_FLOW", 4.0),
    ));
    dump_setup("spray_can", &setup);
    println!("spray can: 12 m/s, ±10°, one second");
    let mut sim = Simulation::new(setup).unwrap();
    let mut last = std::time::Instant::now();
    let seconds = run(&mut sim, |frame, state| {
        let p = &state.particles[0];
        let s = &state.smokes[0];
        dump_points("spray_can", frame, &p.positions);
        dump_smoke("spray_can", frame, s);
        let reach = percentile(p.positions.iter().map(|x| x[0] - nozzle[0]).collect(), 95);
        // The cone: the angle that holds 90 % of the drops, seen from the nozzle.
        let angle = percentile(
            p.positions
                .iter()
                .filter(|x| x[0] - nozzle[0] > 0.05)
                .map(|x| {
                    ((x[1] - nozzle[1]).hypot(x[2]))
                        .atan2(x[0] - nozzle[0])
                        .to_degrees()
                })
                .collect(),
            90,
        );
        let d = s.active_dims();
        let mut front = 0.0f32;
        for (i, v) in s.density.iter().enumerate() {
            if *v > 0.05 {
                front = front.max(
                    s.origin[0]
                        + (s.active_min[0] as usize + i % d[0] as usize) as f32 * s.voxel_size,
                );
            }
        }
        println!(
            "frame {frame:3}: {} drops, 95 % within {:4.1} cm, cone {:4.1}° (half), mean speed {:5.2} m/s; cloud front {:4.1} cm from the nozzle, {:.2} s",
            p.positions.len(),
            reach * 100.0,
            angle,
            mean(
                p.velocities
                    .iter()
                    .map(|v| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt())
            ),
            (front - nozzle[0]) * 100.0,
            last.elapsed().as_secs_f32()
        );
        last = std::time::Instant::now();
    });
    println!("{seconds:.0} s");
}

// ------------------------------------------------------------- soft bodies

/// A UV sphere, `rings` × `sides`, poles shared.
fn ball(centre: Vec3, radius: f32, rings: u32, sides: u32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let mut points = vec![[centre[0], centre[1] + radius, centre[2]]];
    for r in 1..rings {
        let t = r as f32 / rings as f32 * std::f32::consts::PI;
        for s in 0..sides {
            let a = s as f32 / sides as f32 * std::f32::consts::TAU;
            points.push([
                centre[0] + radius * t.sin() * a.cos(),
                centre[1] + radius * t.cos(),
                centre[2] + radius * t.sin() * a.sin(),
            ]);
        }
    }
    points.push([centre[0], centre[1] - radius, centre[2]]);
    let bottom = points.len() as u32 - 1;
    let at = |r: u32, s: u32| 1 + (r - 1) * sides + s % sides;
    let mut triangles = Vec::new();
    for s in 0..sides {
        triangles.push([0, at(1, s + 1), at(1, s)]);
        triangles.push([bottom, at(rings - 1, s), at(rings - 1, s + 1)]);
        for r in 1..rings - 1 {
            triangles.push([at(r, s), at(r, s + 1), at(r + 1, s)]);
            triangles.push([at(r, s + 1), at(r + 1, s + 1), at(r + 1, s)]);
        }
    }
    (points, triangles)
}

fn volume(points: &[Vec3], triangles: &[[u32; 3]]) -> f32 {
    triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| points[i as usize]);
            (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0
        })
        .sum()
}

/// Five soft balls (closed cloth with pressure) of different sizes and
/// stiffness, no gravity, thrown at each other off-centre so they squash,
/// rub and set each other spinning. They should never pass through each
/// other, keep their volume, and leave each other turning.
#[test]
#[ignore = "a showcase scene, run by hand"]
fn soft_bodies_probe() {
    let frames = env("OPERANDI_PROBE_FRAMES", 72.0) as i32;
    let mut settings = probe_settings(frames);
    settings.gravity = [0.0; 3];
    let mut setup = empty(settings);
    let balls: [(Vec3, f32, Vec3, f32); 5] = [
        ([-0.3, 0.02, 0.0], 0.08, [1.2, 0.0, 0.0], 1.0e-6),
        ([0.3, -0.03, 0.0], 0.07, [-1.2, 0.0, 0.0], 1.0e-4),
        ([0.0, 0.3, 0.03], 0.06, [0.0, -1.0, 0.0], 1.0e-5),
        ([0.02, -0.3, -0.02], 0.05, [0.0, 1.1, 0.0], 1.0e-3),
        ([0.0, 0.0, 0.35], 0.06, [0.0, 0.0, -1.0], 1.0e-5),
    ];
    let mut meshes = Vec::new();
    for (k, (c, r, v, bend)) in balls.iter().enumerate() {
        let (points, triangles) = ball(*c, *r, 12, 24);
        let mut cloth = ClothDesc::new(ClothId(40 + k as u64), points.clone(), triangles.clone());
        cloth.pressure = Some(env("OPERANDI_SOFT_PRESSURE", 1.0));
        cloth.bend_compliance = *bend;
        cloth.mass_per_area = 0.5;
        cloth.friction = env("OPERANDI_SOFT_FRICTION", 0.8);
        cloth.thickness = 0.004;
        cloth.self_collide = true;
        // Cloths meet only with Push Bodies on both.
        cloth.push_bodies = std::env::var("OPERANDI_SOFT_NO_PUSH").is_err();
        let _ = v;
        setup.cloths.push(cloth);
        meshes.push(triangles);
    }
    // Start velocities: a rule on the first frame.
    for (k, (_, _, v, _)) in balls.iter().enumerate() {
        for (a, name) in ["vx", "vy", "vz"].iter().enumerate() {
            setup.rules.push(rule(
                &format!("throw {k} {name}"),
                RuleTarget::Cloth(ClothId(40 + k as u64)),
                "frame < 2",
                name,
                &format!("{}", v[a]),
            ));
        }
    }
    dump_setup("soft_bodies", &setup);
    println!("soft bodies: 5 pressurised balls, no gravity");
    let start: Vec<f32> = setup
        .cloths
        .iter()
        .zip(&meshes)
        .map(|(c, t)| volume(&c.points, t))
        .collect();
    let mut sim = Simulation::new(setup).unwrap();
    let mut last = std::time::Instant::now();
    let seconds = run(&mut sim, |frame, state| {
        let mut all = Vec::new();
        let mut kept = Vec::new();
        let mut spin = Vec::new();
        for (k, c) in state.cloths.iter().enumerate() {
            all.extend_from_slice(&c.positions);
            kept.push(volume(&c.positions, &meshes[k]) / start[k]);
            // Spin about the centre: mean |r × v| / r².
            let m: Vec3 = [0, 1, 2].map(|a| mean(c.positions.iter().map(|p| p[a])));
            let mv: Vec3 = [0, 1, 2].map(|a| mean(c.velocities.iter().map(|p| p[a])));
            let w = mean(c.positions.iter().zip(&c.velocities).map(|(p, v)| {
                let r = [p[0] - m[0], p[1] - m[1], p[2] - m[2]];
                let u = [v[0] - mv[0], v[1] - mv[1], v[2] - mv[2]];
                let x = [
                    r[1] * u[2] - r[2] * u[1],
                    r[2] * u[0] - r[0] * u[2],
                    r[0] * u[1] - r[1] * u[0],
                ];
                (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt()
                    / (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).max(1e-6)
            }));
            spin.push(w);
        }
        dump_points("soft_bodies", frame, &all);
        // Points of one ball inside another ball's start-size sphere around its centre.
        let centres: Vec<Vec3> = state
            .cloths
            .iter()
            .map(|c| [0, 1, 2].map(|a| mean(c.positions.iter().map(|p| p[a]))))
            .collect();
        let mut inside = 0;
        for (k, c) in state.cloths.iter().enumerate() {
            for (j, o) in centres.iter().enumerate() {
                if j == k {
                    continue;
                }
                let r = 0.6 * balls[j].1;
                inside += c
                    .positions
                    .iter()
                    .filter(|p| (0..3).map(|a| (p[a] - o[a]).powi(2)).sum::<f32>().sqrt() < r)
                    .count();
            }
        }
        println!(
            "frame {frame:3}: volume kept {:?}, spin {:?} rad/s, points deep inside another ball {inside}, {:.2} s",
            kept.iter()
                .map(|v| (v * 100.0).round() as i32)
                .collect::<Vec<_>>(),
            spin.iter()
                .map(|w| (w * 10.0).round() / 10.0)
                .collect::<Vec<_>>(),
            last.elapsed().as_secs_f32()
        );
        last = std::time::Instant::now();
    });
    println!("{seconds:.0} s");
}
