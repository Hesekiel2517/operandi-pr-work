//! Shallow water on its own (shallow_world.rs, shallow_grid.rs): a lake at
//! rest stays at rest over uneven ground, a closed domain keeps its water,
//! a dam break runs out about as fast as the exact solution says, water
//! runs down a slope and pools, an open side lets it out, sources and
//! drains add and take what they say, rain and soak likewise, the ground
//! comes from the static bodies, and a body moving through the water
//! makes waves.

use crate::abort::Abort;
use crate::results::{BodyState, FrameState};
use crate::shallow::*;
use crate::shallow_world::ShallowWorld;
use crate::shape_cache::ShapeCache;
use crate::test_scenes::*;
use crate::*;

const POOL: ShallowId = ShallowId(500);

/// Ground only (a static box with its top at y = 0) and `extra` bodies.
fn setup_with(extra: Vec<(BodyDesc, ColliderDesc)>) -> SimSetup {
    let mut setup = falling_cubes(0, 48);
    for (b, c) in extra {
        setup.bodies.push(b);
        setup.colliders.push(c);
    }
    setup
}

/// A static box centred at `at` with half extents `half`.
fn block(id: u64, at: Vec3, half: Vec3) -> (BodyDesc, ColliderDesc) {
    let b = body(id, BodyKind::Static, at);
    (b, collider(BodyId(id), ColliderShape::Box { half_extents: half }))
}

/// A 2 m × 2 m domain over the ground, `cell` metres a cell.
fn pool(cell: f32) -> ShallowDesc {
    ShallowDesc::new(POOL, [-1.0, -0.5, -1.0], [1.0, 1.0, 1.0], cell)
}

/// The bodies of `setup` where they start.
fn start_state(setup: &SimSetup) -> FrameState {
    let bodies = (setup.bodies.iter())
        .map(|b| BodyState {
            id: b.id,
            pose: b.start_pose,
            velocity: b.start_velocity,
            asleep: false,
        })
        .collect();
    FrameState {
        frame: setup.settings.frame_start,
        bodies,
        broken: Vec::new(),
        flips: Vec::new(),
        particles: Vec::new(),
        cloths: Vec::new(),
        mpms: Vec::new(),
        smokes: Vec::new(),
        whitewaters: Vec::new(),
        shapes: Vec::new(),
        body_values: Default::default(),
        constraint_values: Default::default(),
    }
}

/// `desc` over `setup` run for `frames` frames with the bodies where they
/// start; every frame's water.
fn run(desc: ShallowDesc, setup: &SimSetup, frames: i32) -> Vec<ShallowFrame> {
    let mut world = ShallowWorld::new(&[desc], setup, &mut ShapeCache::default())
        .unwrap()
        .unwrap();
    let bodies = start_state(setup);
    let mut state = world.start(&bodies);
    let mut out = vec![state[0].clone()];
    for frame in 2..=frames + 1 {
        world.pace(frame);
        world.step(&mut state, (&bodies, &bodies), Vec::new(), frame, &Abort::never());
        out.push(state[0].clone());
    }
    out
}

fn fastest(f: &ShallowFrame) -> f32 {
    f.u.iter().chain(&f.w).fold(0.0f32, |m, v| m.max(v.abs()))
}

#[test]
fn a_lake_at_rest_stays_at_rest_over_uneven_ground() {
    let setup = setup_with(vec![
        block(2, [0.3, 0.1, 0.0], [0.2, 0.1, 0.4]),
        block(3, [-0.4, 0.2, 0.3], [0.1, 0.2, 0.1]),
    ]);
    let mut desc = pool(0.05);
    desc.fills.push(ShallowFill {
        min: [-1.0, -1.0],
        max: [1.0, 1.0],
        level: 0.3,
        velocity: [0.0; 2],
    });
    let frames = run(desc, &setup, 24);
    let last = frames.last().unwrap();
    assert!(fastest(last) < 1.0e-4, "the lake moved: {}", fastest(last));
    // The surface is flat at the level, the block poking out stays dry.
    for (c, &h) in last.depth.iter().enumerate() {
        if h > 0.0 {
            assert!((last.surface[c] - 0.3).abs() < 1.0e-4, "surface {}", last.surface[c]);
        }
    }
    let top = last.cell_at(-0.4, 0.3).unwrap();
    assert_eq!(last.depth[top], 0.0, "the block's top is out of the water");
}

#[test]
fn a_closed_domain_keeps_its_water() {
    let setup = setup_with(vec![block(2, [0.0, 0.05, 0.0], [0.3, 0.05, 0.3])]);
    let mut desc = pool(0.04);
    desc.fills.push(ShallowFill {
        min: [-1.0, -1.0],
        max: [-0.2, 1.0],
        level: 0.4,
        velocity: [0.0; 2],
    });
    let frames = run(desc, &setup, 36);
    let start = frames[0].volume();
    for f in &frames {
        let rel = (f.volume() - start).abs() / start;
        assert!(rel < 1.0e-4, "volume changed by {rel}");
        assert!(f.depth.iter().all(|&h| h >= 0.0 && h.is_finite()));
    }
    assert!(fastest(&frames[6]) > 0.5, "the dam ran");
}

#[test]
fn a_dam_break_over_dry_ground_runs_out_like_ritter_says() {
    // A long channel: water 0.2 m deep on the left half, dry on the
    // right, no friction. Ritter's front runs at 2 √(g h0).
    let setup = setup_with(Vec::new());
    let mut desc = ShallowDesc::new(POOL, [-4.0, -0.5, -0.1], [4.0, 1.0, 0.1], 0.02);
    desc.roughness = 0.0;
    desc.fills.push(ShallowFill {
        min: [-4.0, -1.0],
        max: [0.0, 1.0],
        level: 0.2,
        velocity: [0.0; 2],
    });
    let frames = run(desc, &setup, 12);
    let at = &frames[12];
    let t = 12.0 / 24.0;
    let front_exact = 2.0 * (9.81f32 * 0.2).sqrt() * t;
    // Where the water thins out to a millimetre.
    let row: Vec<f32> = (0..at.nx as usize).map(|i| at.depth[i]).collect();
    let last_wet = row.iter().rposition(|&h| h > 1.0e-3).unwrap();
    let front = at.corner[0] + (last_wet as f32 + 0.5) * at.cell;
    assert!(
        front > 0.6 * front_exact && front < 1.1 * front_exact,
        "front at {front} m, Ritter {front_exact} m"
    );
    // The depth at the dam is 4/9 of the start's (Ritter).
    let dam = at.cell_at(0.0, 0.0).unwrap();
    let h = at.depth[dam];
    assert!((h - 0.2 * 4.0 / 9.0).abs() < 0.02, "depth at the dam {h}");
}

#[test]
fn water_runs_down_a_slope_and_pools_at_the_bottom() {
    // A ramp from the left (high) down to the right, then a wall.
    let ramp = body(2, BodyKind::Static, [0.0, 0.0, 0.0]);
    let points: Vec<Vec3> = vec![
        [-1.0, 0.5, -1.0],
        [-1.0, 0.5, 1.0],
        [1.0, 0.0, -1.0],
        [1.0, 0.0, 1.0],
        [-1.0, -0.1, -1.0],
        [-1.0, -0.1, 1.0],
        [1.0, -0.1, -1.0],
        [1.0, -0.1, 1.0],
    ];
    let shape = ColliderShape::ConvexHull { points };
    let setup = setup_with(vec![(ramp, collider(BodyId(2), shape))]);
    let mut desc = pool(0.05);
    desc.fills.push(ShallowFill {
        min: [-1.0, -1.0],
        max: [-0.6, 1.0],
        level: 0.5,
        velocity: [0.0; 2],
    });
    let frames = run(desc, &setup, 72);
    let last = frames.last().unwrap();
    let high = last.cell_at(-0.8, 0.0).unwrap();
    let low = last.cell_at(0.9, 0.0).unwrap();
    assert!(last.depth[high] < 2.0e-3, "the top ran off: {}", last.depth[high]);
    assert!(last.depth[low] > 5.0e-3, "it pooled at the bottom: {}", last.depth[low]);
    let rel = (last.volume() - frames[0].volume()).abs() / frames[0].volume();
    assert!(rel < 1.0e-4, "volume changed by {rel}");
}

#[test]
fn an_open_side_lets_water_out() {
    let setup = setup_with(Vec::new());
    let mut desc = pool(0.05);
    desc.open_sides.max_x = true;
    desc.fills.push(ShallowFill {
        min: [-1.0, -1.0],
        max: [1.0, 1.0],
        level: 0.1,
        velocity: [0.5, 0.0],
    });
    let frames = run(desc.clone(), &setup, 96);
    let (start, end) = (frames[0].volume(), frames.last().unwrap().volume());
    assert!(end < 0.5 * start, "kept {end} of {start} m³");
    // Out of the open side only: the closed ones hold.
    desc.open_sides = ShallowSides::default();
    let frames = run(desc, &setup, 24);
    let rel = (frames.last().unwrap().volume() - start).abs() / start;
    assert!(rel < 1.0e-4, "closed, it changed by {rel}");
}

#[test]
fn a_source_adds_and_a_drain_takes_what_they_say() {
    let setup = setup_with(Vec::new());
    let mut desc = pool(0.05);
    desc.sources.push(ShallowSource {
        position: [0.2, 0.0, 0.1],
        radius: 0.15,
        rate: 0.002,
        velocity: [0.0; 2],
        frames: Some([2, 25]),
        track: Vec::new(),
        track_first: 0,
    });
    let frames = run(desc.clone(), &setup, 24);
    let added = frames.last().unwrap().volume();
    let expected = 0.002 * 24.0 / 24.0;
    assert!((added - expected).abs() < 1.0e-5, "added {added} m³, not {expected}");
    // A drain where it ran takes it out again, and never more than there is.
    desc.fills.push(ShallowFill {
        min: [-1.0, -1.0],
        max: [1.0, 1.0],
        level: 0.05,
        velocity: [0.0; 2],
    });
    desc.sources[0].rate = -1.0;
    desc.sources[0].frames = None;
    let frames = run(desc, &setup, 48);
    let last = frames.last().unwrap();
    assert!(last.depth.iter().all(|&h| h >= 0.0));
    assert!(last.volume() < frames[0].volume() * 0.95, "it drains: {} of {}", last.volume(), frames[0].volume());
    let over = last.cell_at(0.2, 0.1).unwrap();
    assert!(last.depth[over] < 1.0e-3, "the drain is all but dry: {}", last.depth[over]);
}

#[test]
fn rain_falls_and_soaks_away() {
    let setup = setup_with(Vec::new());
    let mut desc = pool(0.1);
    desc.rain = 0.01;
    let frames = run(desc.clone(), &setup, 24);
    let h = frames.last().unwrap().depth[0];
    assert!((h - 0.01).abs() < 1.0e-5, "a second of rain: {h} m");
    desc.soak = 0.02;
    let frames = run(desc, &setup, 24);
    assert!(frames.last().unwrap().volume() == 0.0, "it soaks faster than it rains");
}

#[test]
fn the_ground_is_the_static_bodies_seen_from_above() {
    let setup = setup_with(vec![block(2, [0.5, 0.25, 0.5], [0.2, 0.25, 0.2])]);
    let world = ShallowWorld::new(&[pool(0.1)], &setup, &mut ShapeCache::default())
        .unwrap()
        .unwrap();
    let run = &world.runs[0];
    let at = |x: f32, z: f32| {
        let f = run.filled();
        run.bed[f.cell_at(x, z).unwrap()]
    };
    assert!((at(0.5, 0.5) - 0.5).abs() < 1.0e-4, "on the block: {}", at(0.5, 0.5));
    assert!(at(-0.5, -0.5).abs() < 1.0e-4, "on the ground: {}", at(-0.5, -0.5));
    // Only the listed ground: without the block it is the floor.
    let mut desc = pool(0.1);
    desc.ground = vec![GROUND_ID];
    let world = ShallowWorld::new(&[desc], &setup, &mut ShapeCache::default())
        .unwrap()
        .unwrap();
    let f = world.runs[0].filled();
    assert!(world.runs[0].bed[f.cell_at(0.5, 0.5).unwrap()].abs() < 1.0e-4);
}

#[test]
fn a_body_moving_through_the_water_makes_waves() {
    // A kinematic post moving along X through still water.
    let post = body(2, BodyKind::Kinematic, [-0.6, 0.2, 0.0]);
    let shape = ColliderShape::Box {
        half_extents: [0.05, 0.3, 0.05],
    };
    let setup = setup_with(vec![(post, collider(BodyId(2), shape))]);
    let mut desc = pool(0.025);
    desc.fills.push(ShallowFill {
        min: [-1.0, -1.0],
        max: [1.0, 1.0],
        level: 0.1,
        velocity: [0.0; 2],
    });
    let mut world = ShallowWorld::new(&[desc], &setup, &mut ShapeCache::default())
        .unwrap()
        .unwrap();
    let mut before = start_state(&setup);
    let mut state = world.start(&before);
    let start_volume = state[0].volume();
    let speed = 1.0;
    for frame in 2..=25 {
        let mut now = before.clone();
        now.frame = frame;
        let post = now.bodies.iter_mut().find(|b| b.id == BodyId(2)).unwrap();
        post.pose.position[0] += speed / 24.0;
        post.velocity.linear = [speed, 0.0, 0.0];
        world.pace(frame);
        world.step(&mut state, (&before, &now), Vec::new(), frame, &Abort::never());
        before = now;
    }
    let f = &state[0];
    let rise = f.surface.iter().zip(&f.depth).filter(|(_, h)| **h > 0.0).fold(0.0f32, |m, (s, _)| m.max(s - 0.1));
    assert!(rise > 0.005, "a bow wave: {rise} m");
    assert!(fastest(f) > 0.05, "the water moves: {}", fastest(f));
    let rel = (f.volume() - start_volume).abs() / start_volume;
    assert!(rel < 1.0e-4, "volume changed by {rel}");
    // Where the post has been the water is back.
    let behind = f.cell_at(-0.5, 0.0).unwrap();
    assert!(f.depth[behind] > 0.03, "behind the post: {}", f.depth[behind]);
}

#[test]
#[ignore]
fn dam_probe() {
    let setup = setup_with(Vec::new());
    let mut desc = ShallowDesc::new(POOL, [-4.0, -0.5, -0.1], [4.0, 1.0, 0.1], 0.005);
    desc.roughness = 0.0;
    desc.fills.push(ShallowFill { min: [-4.0, -1.0], max: [0.0, 1.0], level: 0.2, velocity: [0.0; 2] });
    let frames = run(desc, &setup, 12);
    for f in frames.iter().step_by(3) {
        let row: Vec<f32> = (0..f.nx as usize).map(|i| f.depth[i]).collect();
        let last_wet = row.iter().rposition(|&h| h > 1.0e-3).unwrap();
        let mid = f.nx as usize / 2;
        let urow: Vec<f32> = (0..f.nx as usize + 1).map(|i| f.u[i + 3 * (f.nx as usize + 1)]).collect();
        println!("u {:?}", &urow[mid-5..mid+40].iter().map(|h| (h*100.0).round()).collect::<Vec<_>>());
        println!("front {} fastest {} h_dam {} row {:?}", f.corner[0] + (last_wet as f32 + 0.5) * f.cell, fastest(f), f.depth[mid], &row[mid-5..mid+40].iter().map(|h| (h*1000.0).round()).collect::<Vec<_>>());
    }
}

#[test]
#[ignore]
fn wave_probe() {
    let setup = setup_with(Vec::new());
    let mut desc = ShallowDesc::new(POOL, [-4.0, -0.5, -0.1], [4.0, 1.0, 0.1], 0.02);
    desc.roughness = 0.0;
    desc.fills.push(ShallowFill { min: [-4.0, -1.0], max: [4.0, 1.0], level: 0.1, velocity: [0.0; 2] });
    desc.fills.push(ShallowFill { min: [-0.1, -1.0], max: [0.1, 1.0], level: 0.102, velocity: [0.0; 2] });
    let frames = run(desc, &setup, 24);
    for (n, f) in frames.iter().enumerate().step_by(6) {
        let row: Vec<f32> = (0..f.nx as usize).map(|i| f.depth[i]).collect();
        let peak = (200..400).max_by(|&a, &b| row[a].partial_cmp(&row[b]).unwrap()).unwrap();
        println!("t {} peak at {} expected {}", n as f32 / 24.0, f.corner[0] + (peak as f32 + 0.5) * f.cell, (9.81f32*0.1).sqrt() * n as f32 / 24.0);
    }
}
