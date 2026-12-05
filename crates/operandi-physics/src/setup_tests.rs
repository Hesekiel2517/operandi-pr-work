use crate::test_scenes::*;
use crate::*;

#[test]
fn a_good_setup_validates() {
    falling_cubes(3, 20).validate().unwrap();
    mixed_shapes(20).validate().unwrap();
}

#[test]
fn bad_setups_say_what_is_wrong() {
    let mut s = falling_cubes(1, 20);
    s.bodies.push(s.bodies[1].clone());
    assert!(s.validate().unwrap_err().to_string().contains("twice"));

    let mut s = falling_cubes(1, 20);
    s.colliders[1].body = BodyId(999);
    assert!(
        s.validate()
            .unwrap_err()
            .to_string()
            .contains("missing body 999")
    );

    let mut s = falling_cubes(1, 20);
    s.colliders[1].shape = ColliderShape::Sphere { radius: 0.0 };
    assert!(s.validate().is_err());

    let mut s = falling_cubes(1, 20);
    s.settings.frame_rate.den = 0;
    assert!(s.validate().is_err());

    let mut s = falling_cubes(1, 20);
    s.bodies[1].start_pose.rotation = [0.0; 4];
    assert!(s.validate().is_err());

    let mut s = falling_cubes(1, 20);
    s.bodies[1].mass = MassSpec::Mass(f32::NAN);
    assert!(s.validate().is_err());

    let mut s = falling_cubes(1, 20);
    s.settings.frame_end = 0;
    assert!(s.validate().is_err());
}

#[test]
fn a_track_needs_a_kinematic_body() {
    let mut s = falling_cubes(1, 20);
    s.kinematic_tracks.push(KinematicTrack {
        body: BodyId(100),
        first_frame: 1,
        poses: vec![Pose::IDENTITY],
    });
    assert!(
        s.validate()
            .unwrap_err()
            .to_string()
            .contains("not kinematic")
    );
    s.bodies[1].kind = BodyKind::Kinematic;
    s.validate().unwrap();
}

#[test]
fn the_hash_ignores_input_order_but_not_values() {
    let a = falling_cubes(3, 20);
    let mut b = a.clone();
    b.bodies.reverse();
    b.colliders.reverse();
    assert_eq!(a.setup_hash(), b.setup_hash());

    let mut c = a.clone();
    c.colliders[2].friction = 0.7;
    assert_ne!(a.setup_hash(), c.setup_hash());
}

#[test]
fn tracks_change_the_hash_but_not_the_static_hash() {
    let mut a = falling_cubes(1, 20);
    a.bodies[1].kind = BodyKind::Kinematic;
    let mut b = a.clone();
    b.kinematic_tracks.push(KinematicTrack {
        body: BodyId(100),
        first_frame: 5,
        poses: vec![Pose::at([1.0, 2.0, 3.0])],
    });
    assert_ne!(a.setup_hash(), b.setup_hash());
    assert_eq!(a.static_hash(), b.static_hash());
}

/// The hash is part of the .opsim file, so it must not drift between
/// builds. If this fails on purpose (the setup format changed), every
/// saved cache turns stale; bump the number and say so in the change.
#[test]
fn the_hash_is_pinned() {
    assert_eq!(falling_cubes(2, 48).setup_hash(), 0xc99c_d151_19b9_ac7c);
}

#[test]
fn setups_round_trip_through_json() {
    let setup = mixed_shapes(30);
    let json = serde_json::to_string_pretty(&setup).unwrap();
    let back: SimSetup = serde_json::from_str(&json).unwrap();
    assert_eq!(setup, back);
    assert!(
        !json.contains("kinematic_tracks"),
        "empty optional parts stay out"
    );
}

#[test]
fn track_poses_hold_at_both_ends() {
    let track = KinematicTrack {
        body: BodyId(1),
        first_frame: 10,
        poses: vec![Pose::at([0.0; 3]), Pose::at([1.0, 0.0, 0.0])],
    };
    assert_eq!(track.pose_at(3).unwrap().position[0], 0.0);
    assert_eq!(track.pose_at(11).unwrap().position[0], 1.0);
    assert_eq!(track.pose_at(50).unwrap().position[0], 1.0);
}

#[test]
fn cache_status_outside_the_range_is_missing() {
    let status = CacheStatus {
        frame_start: 5,
        frames: vec![FrameStatus::Valid, FrameStatus::Stale],
    };
    assert_eq!(status.at(5), FrameStatus::Valid);
    assert_eq!(status.at(6), FrameStatus::Stale);
    assert_eq!(status.at(4), FrameStatus::Missing);
    assert_eq!(status.at(7), FrameStatus::Missing);
    assert_eq!(status.valid_count(), 1);
}

#[test]
fn shape_volumes() {
    let cube = ColliderShape::Box {
        half_extents: [0.5; 3],
    };
    assert!((cube.primitive_volume().unwrap() - 1.0).abs() < 1e-6);
    let ball = ColliderShape::Sphere { radius: 1.0 };
    assert!((ball.primitive_volume().unwrap() - 4.18879).abs() < 1e-4);
}
