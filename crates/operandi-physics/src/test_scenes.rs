//! Small setups the tests share.

use crate::setup::*;

pub const GROUND_ID: BodyId = BodyId(1);
/// Earth gravity along -y, m/s².
pub const EARTH_GRAVITY: Vec3 = [0.0, -9.81, 0.0];

pub fn settings(frame_end: i32) -> SolverSettings {
    SolverSettings {
        frame_start: 1,
        frame_end,
        frame_rate: FrameRate { num: 24, den: 1 },
        substeps: 4,
        iterations: 8,
        gravity: EARTH_GRAVITY,
        seed: 7,
        checkpoint_interval: 10,
    }
}

pub fn collider(body: BodyId, shape: ColliderShape) -> ColliderDesc {
    ColliderDesc {
        body,
        shape,
        offset: Pose::IDENTITY,
        friction: 0.5,
        restitution: 0.0,
        margin: 0.0,
        group: CollisionGroup::ALL,
    }
}

pub fn body(id: u64, kind: BodyKind, position: Vec3) -> BodyDesc {
    BodyDesc {
        id: BodyId(id),
        kind,
        mass: MassSpec::Density(1000.0),
        start_pose: Pose::at(position),
        start_velocity: Velocity::default(),
        may_sleep: true,
    }
}

/// A static ground box whose top is at y = 0.
pub fn ground() -> (BodyDesc, ColliderDesc) {
    let ground = body(GROUND_ID.0, BodyKind::Static, [0.0, -0.5, 0.0]);
    let shape = ColliderShape::Box {
        half_extents: [20.0, 0.5, 20.0],
    };
    (ground, collider(GROUND_ID, shape))
}

/// A ground and `count` unit cubes stacked loosely above it, a little
/// offset so they tumble.
pub fn falling_cubes(count: u64, frame_end: i32) -> SimSetup {
    let (ground, ground_collider) = ground();
    let mut bodies = vec![ground];
    let mut colliders = vec![ground_collider];
    for i in 0..count {
        let id = 100 + i;
        let y = 1.0 + 1.2 * i as f32;
        let x = 0.15 * (i % 3) as f32;
        bodies.push(body(id, BodyKind::Dynamic, [x, y, 0.0]));
        let shape = ColliderShape::Box {
            half_extents: [0.5; 3],
        };
        colliders.push(collider(BodyId(id), shape));
    }
    SimSetup {
        settings: settings(frame_end),
        bodies,
        colliders,
        kinematic_tracks: Vec::new(),
    }
}

/// One sphere, one capsule and one box falling side by side.
pub fn mixed_shapes(frame_end: i32) -> SimSetup {
    let (ground, ground_collider) = ground();
    let shapes = [
        ColliderShape::Sphere { radius: 0.5 },
        ColliderShape::Capsule {
            half_height: 0.5,
            radius: 0.3,
        },
        ColliderShape::Box {
            half_extents: [0.4, 0.3, 0.2],
        },
    ];
    let mut setup = SimSetup {
        settings: settings(frame_end),
        bodies: vec![ground],
        colliders: vec![ground_collider],
        kinematic_tracks: Vec::new(),
    };
    for (i, shape) in shapes.into_iter().enumerate() {
        let id = 200 + i as u64;
        setup
            .bodies
            .push(body(id, BodyKind::Dynamic, [2.0 * i as f32, 2.0, 0.0]));
        setup.colliders.push(collider(BodyId(id), shape));
    }
    setup
}
