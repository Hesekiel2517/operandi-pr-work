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
        frames: PackedFrames::from_frames(&frames).unwrap(),
        bones: Vec::new(),
        slide: 0.0,
        fibres: Vec::new(),
        surface: None,
        triangles: Vec::new(),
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
    f.frames = PackedFrames::from_frames(&slid(&points[1..], 5, |_| 0.0)).unwrap();
    f.weights = vec![1.0; points.len()];
    bad.push(f);
    let mut f = good.clone();
    f.weights = vec![1.0; 2];
    bad.push(f);
    let mut f = good.clone();
    f.damping = f32::NAN;
    bad.push(f);
    let mut f = good.clone();
    f.frames = PackedFrames::default();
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

/// A solid 40 cm box with a 12 cm bone box in its middle that slides
/// 0.5 m along X over the first second and then stops; no Follow spring.
fn boned_box() -> (ClothDesc, FollowBone) {
    let (points, triangles) = box_points(2);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points.clone(), triangles);
    let mut s = SolidDesc::new(0.08);
    s.stiffness = 5.0e4;
    desc.extensions.push(s.extension());
    let last = 3 * SECOND;
    let slide = |f: i32| 0.5 * ((f - 1) as f32 / SECOND as f32).min(1.0);
    let (bone_points, bone_triangles) = boxed(1, [0.12; 3], [0.0, 1.0, 0.0]);
    let bone = FollowBone {
        triangles: bone_triangles,
        frames: PackedFrames::from_frames(&slid(&bone_points, last, slide)).unwrap(),
        margin: 0.0,
    };
    let mut f = follow(slid(&points, last, |_| 0.0), 0.0, 0.0);
    f.bones.push(bone.clone());
    desc.extensions.push(f.extension());
    desc.gravity_scale = 0.0;
    desc.drag_normal = 0.0;
    desc.drag_tangent = 0.0;
    desc.substeps = 10;
    desc.damping = 1.0;
    (desc, bone)
}

#[test]
fn a_bone_inside_holds_its_flesh_and_carries_the_rest() {
    let (desc, _) = boned_box();
    let n = desc.points.len();
    let last = 3 * SECOND;
    let sim = run(scene(desc, last), last);
    let start = cloth(&sim, 1);
    // The interior points inside the bone at the start.
    let inside: Vec<usize> = (n..start.positions.len())
        .filter(|&i| {
            start.positions[i]
                .iter()
                .zip([0.0, 1.0, 0.0])
                .all(|(v, c)| (v - c).abs() < 0.06)
        })
        .collect();
    assert!(!inside.is_empty(), "the fill has points inside the bone");
    let mid = cloth(&sim, SECOND / 2 + 1);
    let moved = 0.5 * (SECOND / 2) as f32 / SECOND as f32;
    for &i in &inside {
        let dx = mid.positions[i][0] - start.positions[i][0];
        assert!(
            (dx - moved).abs() < 1e-3,
            "held exactly by the bone: {dx} vs {moved}"
        );
    }
    // The skin isn't held: it swings round the bone on its own.
    let swing = (2..=SECOND)
        .map(|f| {
            let bone = 0.5 * (f - 1) as f32 / SECOND as f32;
            (mean_x(&cloth(&sim, f).positions[..n]) - bone).abs()
        })
        .fold(0.0, f32::max);
    assert!(swing > 0.003, "the skin moves on its own: {swing}");
    let _ = mid;
    let end = mean_x(&cloth(&sim, last).positions[..n]);
    assert!((end - 0.5).abs() < 0.05, "the flesh came along: {end}");
}

#[test]
fn a_bone_has_to_match_its_frames() {
    let (mut desc, mut bone) = boned_box();
    let fewer = vec![bone.frames.frame(0).to_vec(); bone.frames.len() - 1];
    bone.frames = PackedFrames::from_frames(&fewer).unwrap();
    let e = desc.extensions.last_mut().unwrap();
    let mut f = FollowDesc::read(e).unwrap();
    f.bones = vec![bone];
    *e = f.extension();
    assert!(Simulation::new(scene(desc, 5)).is_err());
}

/// A flat 40 cm sheet whose targets rise 10 cm and move 20 cm along X
/// over the first half second; with `slide` it keeps to the surface's
/// height but not to its place along it. Returns the sheet's mean rise
/// and mean shift along X at the end.
fn sheet_moved(slide: f32) -> (f32, f32) {
    let (points, triangles) = grid(6, 0.4, [0.0, 1.0, 0.0], false);
    let last = SECOND;
    let frames: Vec<Vec<Vec3>> = (1..=last)
        .map(|f| {
            let k = ((f - 1) as f32 / (SECOND / 2) as f32).min(1.0);
            points
                .iter()
                .map(|p| [p[0] + 0.2 * k, p[1] + 0.1 * k, p[2]])
                .collect()
        })
        .collect();
    let mut desc = ClothDesc::new(ClothId(CLOTH), points.clone(), triangles.clone());
    let mut f = follow(frames, 20.0, 1.0);
    f.slide = slide;
    f.triangles = triangles;
    desc.extensions.push(f.extension());
    desc.gravity_scale = 0.0;
    desc.drag_normal = 0.0;
    desc.drag_tangent = 0.0;
    let sim = run(scene(desc, last), last);
    let end = cloth(&sim, last).positions;
    let mean = |k: usize| {
        let moved: f32 = end.iter().zip(&points).map(|(e, p)| e[k] - p[k]).sum();
        moved / points.len() as f32
    };
    (mean(1), mean(0))
}

#[test]
fn a_sliding_layer_keeps_to_the_surface_but_not_to_its_place_on_it() {
    let (rise, shift) = sheet_moved(0.0);
    assert!(
        (rise - 0.1).abs() < 0.01 && (shift - 0.2).abs() < 0.01,
        "{rise} {shift}"
    );
    let (rise, shift) = sheet_moved(1.0);
    assert!(
        (rise - 0.1).abs() < 0.01,
        "it still rides up with the surface: {rise}"
    );
    assert!(shift < 0.02, "it slides instead of moving along: {shift}");
}

#[test]
fn slide_is_checked() {
    let (points, triangles) = box_points(1);
    let mut f = follow(vec![points.clone()], 5.0, 0.5);
    f.slide = 0.5;
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.extensions.push(f.extension());
    assert!(
        Simulation::new(scene(desc, 5)).is_err(),
        "sliding needs triangles"
    );
}

/// A 40 cm solid box with a fibre along X through its middle, firing
/// from 0 to `firing` over the first half second. Returns the spread
/// along X and the spread across (Y) of the solid's interior near the
/// line, at the start and at the end.
fn fired_box(firing: f32) -> ((f32, f32), (f32, f32)) {
    let (points, triangles) = box_points(3);
    let mut desc = ClothDesc::new(ClothId(CLOTH), points.clone(), triangles);
    let mut s = SolidDesc::new(0.08);
    s.stiffness = 2.0e4;
    desc.extensions.push(s.extension());
    let last = SECOND;
    let mut f = follow(slid(&points, last, |_| 0.0), 0.0, 1.0);
    f.fibres.push(FollowFibre {
        ends: vec![[[-0.2, 1.0, 0.0], [0.2, 1.0, 0.0]]; last as usize],
        firing: (1..=last)
            .map(|k| firing * ((k - 1) as f32 / (SECOND / 2) as f32).min(1.0))
            .collect(),
        reach: 0.15,
        contraction: 0.4,
        frequency: 10.0,
    });
    desc.extensions.push(f.extension());
    desc.gravity_scale = 0.0;
    desc.drag_normal = 0.0;
    desc.drag_tangent = 0.0;
    desc.damping = 1.0;
    let sim = run(scene(desc, last), last);
    let first = cloth(&sim, 1).positions;
    let near: Vec<usize> = (0..first.len())
        .filter(|&i| (first[i][1] - 1.0).abs() < 0.12 && first[i][2].abs() < 0.12)
        .collect();
    let spread = |frame: i32| {
        let p = cloth(&sim, frame).positions;
        let width = |k: usize, c: f32| {
            near.iter().map(|&i| (p[i][k] - c).abs()).sum::<f32>() / near.len() as f32
        };
        (width(0, 0.0), width(1, 1.0))
    };
    (spread(1), spread(last))
}

#[test]
fn firing_fibres_gather_the_flesh_along_them_and_swell_it() {
    let (start, end) = fired_box(1.0);
    assert!(
        end.0 < start.0 * 0.9,
        "it shortens along the fibre: {start:?} {end:?}"
    );
    assert!(
        end.1 > start.1 * 1.02,
        "and grows round it: {start:?} {end:?}"
    );
    let (start, end) = fired_box(0.0);
    assert!(
        (end.0 - start.0).abs() < 0.002,
        "unfired it stays: {start:?} {end:?}"
    );
}

#[test]
fn a_relaxed_fibre_doesnt_hold_the_flesh() {
    let fall = |fibre: bool| {
        let (points, triangles) = box_points(3);
        let mut desc = ClothDesc::new(ClothId(CLOTH), points.clone(), triangles);
        let mut s = SolidDesc::new(0.08);
        s.stiffness = 2.0e4;
        desc.extensions.push(s.extension());
        let last = SECOND / 2;
        let mut f = follow(slid(&points, last, |_| 0.0), 0.0, 1.0);
        if fibre {
            f.fibres.push(FollowFibre {
                ends: vec![[[-0.2, 1.0, 0.0], [0.2, 1.0, 0.0]]; last as usize],
                firing: vec![0.0; last as usize],
                reach: 0.15,
                contraction: 0.4,
                frequency: 10.0,
            });
        }
        desc.extensions.push(f.extension());
        desc.collide = false;
        let sim = run(scene(desc, last), last);
        let p = cloth(&sim, last).positions;
        1.0 - p.iter().map(|p| p[1]).sum::<f32>() / p.len() as f32
    };
    let (free, relaxed) = (fall(false), fall(true));
    assert!(free > 0.5, "it falls: {free}");
    assert!(
        (relaxed - free).abs() < 0.01 * free,
        "an unfired fibre lets it fall too: {free} {relaxed}"
    );
}

#[test]
fn a_fibre_has_to_match_its_frames() {
    let (points, triangles) = box_points(1);
    let mut f = follow(vec![points.clone(); 3], 5.0, 0.5);
    f.fibres.push(FollowFibre {
        ends: vec![[[0.0; 3], [0.1, 0.0, 0.0]]; 2],
        firing: vec![0.0; 3],
        reach: 0.1,
        contraction: 0.3,
        frequency: 5.0,
    });
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.extensions.push(f.extension());
    assert!(Simulation::new(scene(desc, 3)).is_err());
}

/// A body sheet that follows targets rising 10 cm and moving 20 cm
/// along X over the first half second, and a skin sheet 2 cm over it
/// following the body's simulated surface with `slide`. Returns the
/// skin's mean rise and mean shift along X at the end, and the body's.
fn skin_on_body(slide: f32) -> ((f32, f32), (f32, f32)) {
    let (sim, skin_points, points) = skin_and_body(slide, false);
    let state = &sim.frame(SECOND).unwrap().state.cloths;
    let moved = |id: u64, from: &[Vec3]| {
        let end = &state.iter().find(|c| c.cloth.0 == id).unwrap().positions;
        let mean = |k: usize| {
            end.iter().zip(from).map(|(e, p)| e[k] - p[k]).sum::<f32>() / from.len() as f32
        };
        (mean(1), mean(0))
    };
    (moved(CLOTH, &skin_points), moved(BODY, &points))
}

/// The cloth that `skin_and_body` makes the body: one that comes after
/// the skin, or before it.
const BODY: u64 = CLOTH + 1;
const BODY_FIRST: u64 = CLOTH - 1;

/// The setup of [`skin_on_body`], simulated for a second, with the body
/// a cloth of lower id than the skin when `body_first` or of higher id. Returns the simulation and the skin's
/// and the body's points at rest.
fn skin_and_body(slide: f32, body_first: bool) -> (Simulation, Vec<Vec3>, Vec<Vec3>) {
    let (points, triangles) = grid(6, 0.4, [0.0, 1.0, 0.0], false);
    let last = SECOND;
    let frames: Vec<Vec<Vec3>> = (1..=last)
        .map(|f| {
            let k = ((f - 1) as f32 / (SECOND / 2) as f32).min(1.0);
            (points.iter())
                .map(|p| [p[0] + 0.2 * k, p[1] + 0.1 * k, p[2]])
                .collect()
        })
        .collect();
    let calm = |d: &mut ClothDesc| {
        d.gravity_scale = 0.0;
        d.drag_normal = 0.0;
        d.drag_tangent = 0.0;
        d.collide = false;
    };
    let id = if body_first { BODY_FIRST } else { BODY };
    let mut body = ClothDesc::new(ClothId(id), points.clone(), triangles.clone());
    body.extensions.push(follow(frames, 30.0, 1.0).extension());
    calm(&mut body);
    let skin_points: Vec<Vec3> = points.iter().map(|p| [p[0], p[1] + 0.02, p[2]]).collect();
    let mut skin = ClothDesc::new(ClothId(CLOTH), skin_points.clone(), triangles.clone());
    let mut f = follow(vec![skin_points.clone(); last as usize], 15.0, 1.0);
    f.slide = slide;
    f.surface = Some(FollowSurface {
        cloth: ClothId(id),
        triangles,
        rest: points.clone(),
    });
    skin.extensions.push(f.extension());
    calm(&mut skin);
    let mut setup = scene(skin, last);
    setup.cloths.push(body);
    (run(setup, last), skin_points, points)
}

/// How far, at most over the second of [`skin_and_body`], the skin's
/// mean height strays from 2 cm over the body's.
fn skin_lag(body_first: bool) -> f32 {
    let (sim, _, _) = skin_and_body(0.0, body_first);
    let body = if body_first { BODY_FIRST } else { BODY };
    let height = |state: &[ClothFrame], id: u64| {
        let c = state.iter().find(|c| c.cloth.0 == id).unwrap();
        c.positions.iter().map(|p| p[1]).sum::<f32>() / c.positions.len() as f32
    };
    (1..=SECOND)
        .map(|f| {
            let state = &sim.frame(f).unwrap().state.cloths;
            (height(state, CLOTH) - height(state, body) - 0.02).abs()
        })
        .fold(0.0, f32::max)
}

#[test]
fn a_skin_rides_on_a_simulated_body_and_slides_over_it() {
    let (skin, body) = skin_on_body(0.0);
    assert!(
        (body.0 - 0.1).abs() < 0.01 && (body.1 - 0.2).abs() < 0.01,
        "body {body:?}"
    );
    assert!(
        (skin.0 - 0.1).abs() < 0.01 && (skin.1 - 0.2).abs() < 0.02,
        "skin goes along {skin:?}"
    );
    let (skin, _) = skin_on_body(1.0);
    assert!(
        (skin.0 - 0.1).abs() < 0.01,
        "it still rides up with the body: {skin:?}"
    );
    assert!(skin.1.abs() < 0.03, "it slides over the body: {skin:?}");
}

#[test]
fn a_skin_keeps_as_close_to_its_body_whichever_has_the_lower_id() {
    let (lower, higher) = (skin_lag(true), skin_lag(false));
    assert!(lower < 0.002, "read where the body ends the frame: {lower}");
    assert!(
        (lower - higher).abs() < 1e-6,
        "the body steps first either way: {lower} {higher}"
    );
}

#[test]
fn a_cloth_cant_follow_its_own_surface() {
    let (points, triangles) = box_points(1);
    let mut f = follow(vec![points.clone()], 5.0, 0.5);
    f.surface = Some(FollowSurface {
        cloth: ClothId(CLOTH),
        triangles: triangles.clone(),
        rest: points.clone(),
    });
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, triangles);
    desc.extensions.push(f.extension());
    assert!(Simulation::new(scene(desc, 3)).is_err());
}
