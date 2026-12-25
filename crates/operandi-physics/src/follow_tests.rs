//! Follow Animation (`follow_extension.rs`): a fully weighted cloth keeps
//! to its animation, an unweighted point falls freely, a soft pull lags,
//! overshoots and settles (jiggle) while damping calms it, a solid's
//! interior follows its skin, and bad settings are refused.

use crate::cloth_tests::*;
use crate::solid_fill_tests::boxed;
use crate::*;

/// A 40 cm box of `n` cells a side, held 1 m above the ground.
fn box_points(n: u32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    boxed(n, [0.4; 3], [0.0, 1.0, 0.0])
}

/// Targets for `points` over frames 1 to `last`: shifted along X by
/// `slide(frame)`.
fn slid(points: &[Vec3], last: i32, slide: impl Fn(i32) -> f32) -> Vec<Vec<Vec3>> {
    (1..=last)
        .map(|f| {
            let dx = slide(f);
            points.iter().map(|p| [p[0] + dx, p[1], p[2]]).collect()
        })
        .collect()
}

fn follow(frames: Vec<Vec<Vec3>>, frequency: f32, damping: f32) -> FollowDesc {
    FollowDesc {
        frequency,
        damping,
        weights: Vec::new(),
        first_frame: 1,
        frames,
    }
}

/// The mean X of `points`.
fn mean_x(points: &[Vec3]) -> f32 {
    points.iter().map(|p| p[0]).sum::<f32>() / points.len() as f32
}

/// A skin box (or a solid one) that follows targets sliding 0.5 m along
/// X over the first `move_frames` frames, then holding still.
fn sliding_box(solid: bool, frequency: f32, damping: f32, move_frames: i32) -> ClothDesc {
    let (points, triangles) = box_points(2);
    let slide = |f: i32| 0.5 * ((f - 1) as f32 / move_frames as f32).min(1.0);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points.clone(), triangles);
    if solid {
        let mut s = SolidDesc::new(0.1);
        s.stiffness = 2.0e5;
        desc.extensions.push(s.extension());
    }
    let last = 3 * SECOND;
    let f = follow(slid(&points, last, slide), frequency, damping);
    desc.extensions.push(f.extension());
    desc.gravity_scale = 0.0;
    desc.drag_normal = 0.0;
    desc.drag_tangent = 0.0;
    desc.substeps = 10;
    desc
}

/// The box's mean X per frame, 1 to `last`.
fn track_x(desc: ClothDesc, last: i32, mesh_only: bool) -> Vec<f32> {
    let n = desc.points.len();
    let sim = run(scene(desc, last), last);
    (1..=last)
        .map(|f| {
            let c = cloth(&sim, f);
            let p = if mesh_only {
                &c.positions[..n]
            } else {
                &c.positions[n..]
            };
            mean_x(p)
        })
        .collect()
}

#[test]
fn a_stiff_follow_keeps_to_the_animation() {
    let desc = sliding_box(false, 30.0, 1.0, SECOND);
    let xs = track_x(desc, 2 * SECOND, true);
    // Halfway through the slide, and once it has stopped.
    let half = xs[(SECOND / 2) as usize];
    let want = 0.5 * (SECOND / 2) as f32 / SECOND as f32;
    assert!(
        (half - want).abs() < 0.02,
        "with the slide: {half} vs {want}"
    );
    let end = *xs.last().unwrap();
    assert!((end - 0.5).abs() < 0.005, "where it stopped: {end}");
}

#[test]
fn a_point_without_weight_falls_freely() {
    let (points, triangles) = box_points(1);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points.clone(), triangles);
    let mut f = follow(slid(&points, SECOND, |_| 0.0), 30.0, 1.0);
    // The first point is free, the others held to their place.
    f.weights = vec![1.0; points.len()];
    f.weights[0] = 0.0;
    desc.extensions.push(f.extension());
    desc.stretch_compliance = 1.0;
    desc.bend_compliance = 1.0;
    let sim = run(scene(desc, 10), 10);
    let c = cloth(&sim, 10);
    let fell = points[0][1] - c.positions[0][1];
    let held = (points[1][1] - c.positions[1][1]).abs();
    assert!(fell > 0.05, "the free point fell: {fell}");
    assert!(held < 0.02, "a held point stays: {held}");
}

/// How far the box swings past where its animation stopped.
fn overshoot(damping: f32) -> f32 {
    let desc = sliding_box(false, 2.0, damping, 4);
    let xs = track_x(desc, 2 * SECOND, true);
    xs.iter().map(|x| x - 0.5).fold(f32::NEG_INFINITY, f32::max)
}

#[test]
fn a_soft_follow_jiggles_and_damping_calms_it() {
    let (loose, damped) = (overshoot(0.05), overshoot(1.0));
    assert!(loose > 0.05, "a loose pull swings past the stop: {loose}");
    assert!(
        damped < loose * 0.5,
        "damping swings less: {damped} vs {loose}"
    );
    // And the loose one settles at its animation in the end.
    let desc = sliding_box(false, 2.0, 0.3, 4);
    let xs = track_x(desc, 3 * SECOND, true);
    let end = *xs.last().unwrap();
    assert!((end - 0.5).abs() < 0.02, "settles where it stopped: {end}");
}

#[test]
fn a_solids_inside_follows_its_skin() {
    let desc = sliding_box(true, 3.0, 0.5, SECOND);
    let xs = track_x(desc, 3 * SECOND, false);
    let end = *xs.last().unwrap();
    assert!(xs.iter().all(|x| x.is_finite()));
    assert!((end - 0.5).abs() < 0.03, "the interior came along: {end}");
}

#[test]
fn a_solid_follows_with_or_without_its_cage() {
    for cage in [false, true] {
        let mut desc = sliding_box(true, 3.0, 0.5, SECOND);
        crate::solid_tests::change_solid(&mut desc, |s| s.cage = cage);
        let xs = track_x(desc, 3 * SECOND, true);
        let end = *xs.last().unwrap();
        assert!(
            (end - 0.5).abs() < 0.03,
            "cage {cage}: the mesh came along: {end}"
        );
    }
}

#[test]
fn bad_follow_settings_are_refused() {
    let (points, triangles) = box_points(1);
    let good = follow(slid(&points, 5, |_| 0.0), 3.0, 0.5);
    let mut bad = Vec::new();
    let mut f = good.clone();
    f.frequency = -1.0;
    bad.push(f);
    let mut f = good.clone();
    f.frames[2].pop();
    bad.push(f);
    let mut f = good.clone();
    f.weights = vec![1.0; 2];
    bad.push(f);
    let mut f = good.clone();
    f.damping = f32::NAN;
    bad.push(f);
    let mut f = good.clone();
    f.frames.clear();
    bad.push(f);
    for f in bad {
        let mut desc = ClothDesc::new(ClothId(CLOTH), points.clone(), triangles.clone());
        desc.extensions.push(f.extension());
        assert!(Simulation::new(scene(desc, 5)).is_err());
    }
    let mut desc = ClothDesc::new(ClothId(CLOTH), points.clone(), triangles.clone());
    desc.extensions.push(good.extension());
    assert!(Simulation::new(scene(desc, 5)).is_ok());
}

#[test]
fn a_followed_run_resumes_exactly() {
    let end = 20;
    let setup = scene(sliding_box(true, 2.0, 0.2, 6), end);
    let straight = run(setup.clone(), end);
    let half = run(setup.clone(), end / 2);
    let path = crate::opsim_tests::scratch("follow").join("f.opsim");
    half.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup).unwrap();
    let no = std::sync::atomic::AtomicBool::new(false);
    loaded.advance_to(end, &no, |_| {}).unwrap();
    assert_eq!(cloth(&loaded, end), cloth(&straight, end));
}
