//! Packed motion (`packed_frames.rs`) in a Follow Animation: it is shared
//! and stays out of the setup's JSON, the setup's fingerprint still
//! changes with any point of it, and a setup file can give it as lists.

use crate::cloth_tests::*;
use crate::*;

const FRAMES: usize = 50;

/// A sheet's points rising a little each frame.
fn rising(points: &[Vec3]) -> Vec<Vec<Vec3>> {
    (0..FRAMES)
        .map(|f| {
            let up = f as f32 * 0.01;
            points.iter().map(|p| [p[0], p[1] + up, p[2]]).collect()
        })
        .collect()
}

/// A bone with the sheet's points, 1 cm over them.
fn bone_rising(points: &[Vec3]) -> Vec<Vec<Vec3>> {
    let over: Vec<Vec3> = points.iter().map(|p| [p[0], p[1] + 0.01, p[2]]).collect();
    rising(&over)
}

fn follow(frames: &[Vec<Vec3>]) -> FollowDesc {
    FollowDesc {
        frequency: 20.0,
        damping: 1.0,
        weights: Vec::new(),
        first_frame: 1,
        frames: PackedFrames::from_frames(frames).unwrap(),
        bones: Vec::new(),
        slide: 0.0,
        fibres: Vec::new(),
        surface: None,
        triangles: Vec::new(),
    }
}

/// A sheet that follows `f`, and a small bone rising with it.
fn sheet(f: impl FnOnce(&mut Vec<Vec<Vec3>>)) -> SimSetup {
    let (points, triangles) = grid(4, 0.4, [0.0, 1.0, 0.0], false);
    let mut frames = rising(&points);
    f(&mut frames);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points.clone(), triangles.clone());
    let mut follow = follow(&frames);
    follow.bones.push(FollowBone {
        triangles,
        frames: PackedFrames::from_frames(&bone_rising(&points)).unwrap(),
        margin: 0.0,
    });
    desc.extensions.push(follow.extension());
    scene(desc, FRAMES as i32)
}

#[test]
fn packed_motion_is_shared_and_stays_out_of_the_json() {
    let setup = sheet(|_| {});
    let entry = &setup.cloths[0].extensions[0];
    let read = FollowDesc::read(entry).unwrap();
    assert!(read.frames.shares(&entry.frames[0]), "no copy is made");
    assert!(read.bones[0].frames.shares(&entry.frames[1]));
    assert!(setup.clone().cloths[0].extensions[0].frames[0].shares(&entry.frames[0]));
    let text = |frames: usize| {
        let (points, _) = grid(4, 0.4, [0.0, 1.0, 0.0], false);
        let entry = follow(&rising(&points)[..frames]).extension();
        serde_json::to_string(&entry).unwrap().len()
    };
    assert!(
        text(FRAMES) < text(2) + 8,
        "more frames don't make more JSON: {} {}",
        text(FRAMES),
        text(2)
    );
}

#[test]
fn the_fingerprint_changes_with_any_point_of_any_frame() {
    let hash = sheet(|_| {}).setup_hash();
    assert_eq!(hash, sheet(|_| {}).setup_hash(), "the same motion");
    for (f, p) in [(0, 0), (FRAMES / 2, 7), (FRAMES - 1, 3)] {
        let moved = sheet(|frames| frames[f][p][2] += 1.0e-6);
        assert_ne!(hash, moved.setup_hash(), "frame {f}, point {p}");
    }
}

#[test]
fn a_setup_file_gives_the_motion_as_lists() {
    let setup = sheet(|_| {});
    let mut json = serde_json::to_value(&setup).unwrap();
    // Written out, a setup names its motion only by fingerprint.
    let lost: SimSetup = serde_json::from_value(json.clone()).unwrap();
    let error = Simulation::new(lost).err().unwrap().to_string();
    assert!(error.contains("list of points per frame"), "{error}");
    let (points, _) = grid(4, 0.4, [0.0, 1.0, 0.0], false);
    let lists = serde_json::to_value(rising(&points)).unwrap();
    let desc = &mut json["cloths"][0]["extensions"][0]["desc"];
    desc["frames"] = lists;
    desc["bones"][0]["frames"] = serde_json::to_value(bone_rising(&points)).unwrap();
    let listed: SimSetup = serde_json::from_value(json).unwrap();
    let end = 10;
    assert_eq!(
        cloth(&run(listed, end), end),
        cloth(&run(setup, end), end),
        "it runs the same"
    );
}

#[test]
fn every_frame_has_every_point() {
    let (points, _) = grid(1, 0.4, [0.0, 1.0, 0.0], false);
    let mut frames = rising(&points);
    frames[2].pop();
    assert!(PackedFrames::from_frames(&frames).is_err());
    assert!(PackedFrames::new(3, vec![[0.0; 3]; 7]).is_err());
    assert!(PackedFrames::from_frames(&[]).is_err());
}
