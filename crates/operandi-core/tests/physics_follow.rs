//! Follow Animation, core side: a cloth or solid on a skinned arm keeps
//! to the skin's shape while the elbow bends, a soft pull lags behind the
//! bend and swings past it before it settles, points out of the Follow
//! map are free, and the settings undo, check their ranges, show in the
//! query, save and reopen (left out of the file at their defaults) and
//! save as their version. Names and defaults are provisional (PHYS-Q15).
#![cfg(feature = "physics")]
use glam::DVec3;
use operandi_core::evaluate::Purpose;
use operandi_core::*;
use serde_json::Value;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn err(e: &mut Editor, text: &str) -> String {
    command_line::run_line(e, text)
        .expect("headless")
        .expect_err("should be refused")
}

fn answer(e: &mut Editor, text: &str) -> Value {
    let answer = command_line::run_line(e, text)
        .expect("headless")
        .expect("answers")
        .expect("some JSON");
    serde_json::from_str(&answer).unwrap()
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

fn last(e: &Editor) -> u64 {
    e.scene.items.last().unwrap().id
}

/// The bend ends at this frame; the arm then holds still.
const BEND_END: i64 = 8;
const END: i64 = 40;

/// A forearm along X from -0.4 to 0.9 (a segmented box) bound to a
/// shoulder, elbow and wrist, its elbow keyed from straight to a right
/// angle by frame [`BEND_END`]. Returns the editor and the mesh.
fn bending_arm() -> (Editor, u64) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let mesh = last(&e);
    e.scene.item_mut(mesh).unwrap().mesh = primitive::segmented_cube(
        DVec3::new(0.25, 0., 0.),
        DVec3::new(1.3, 0.2, 0.2),
        [13, 2, 2],
    )
    .unwrap()
    .into();
    ok(&mut e, "operandi.skel.add position:-0.4,0,0 name:Shoulder");
    let shoulder = last(&e);
    ok(
        &mut e,
        &format!("operandi.skel.add position:0.25,0,0 parent:{shoulder} name:Elbow"),
    );
    let elbow = last(&e);
    ok(
        &mut e,
        &format!("operandi.skel.add position:0.9,0,0 parent:{elbow} name:Wrist"),
    );
    ok(&mut e, "operandi.anim.setup on:true");
    ok(
        &mut e,
        &format!("operandi.skin.bind items:{mesh} root:{shoulder} type:distance"),
    );
    ok(&mut e, "operandi.anim.setup on:false");
    for (frame, angle) in [(1, 0.0), (BEND_END, 90.0)] {
        ok(
            &mut e,
            &format!("operandi.key.add channel:{elbow}:rot.X frame:{frame} value:{angle}"),
        );
    }
    (e, mesh)
}

/// Item `id`'s points at `frame` as the scene shows them, world space.
fn shown_at(e: &mut Editor, id: u64, frame: i64) -> Vec<DVec3> {
    go_to(e, frame);
    let shown = e.evaluated(Purpose::Final);
    let world = shown.world_matrix(id).unwrap();
    let item = shown.item(id).unwrap();
    (item.mesh.vertices.iter())
        .map(|p| world.transform_point3(*p))
        .collect()
}

/// The skin's shape at each of `frames`, before the mesh is cloth.
fn skinned(e: &mut Editor, id: u64, frames: &[i64]) -> Vec<Vec<DVec3>> {
    frames.iter().map(|&f| shown_at(e, id, f)).collect()
}

/// The largest distance between matching points.
fn apart(a: &[DVec3], b: &[DVec3]) -> f64 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(p, q)| p.distance(*q))
        .fold(0.0, f64::max)
}

/// The arm made cloth with Follow Animation at `frequency` and `damping`
/// and gravity off, plus `more` settings; simulated to [`END`].
fn follow(e: &mut Editor, id: u64, frequency: f64, damping: f64, more: &[&str]) {
    ok(e, &format!("operandi.physics.cloth.make item:{id}"));
    let sets = [
        "attr:follow value:true".to_string(),
        format!("attr:followFrequency value:{frequency}"),
        format!("attr:followDamping value:{damping}"),
        "attr:gravityScale value:0".to_string(),
        "attr:drag value:0".to_string(),
        "attr:dragAlong value:0".to_string(),
    ];
    let more = more.iter().map(|s| s.to_string());
    for set in sets.into_iter().chain(more) {
        ok(e, &format!("operandi.physics.cloth.set item:{id} {set}"));
    }
    ok(e, &format!("operandi.physics.simulate frame:{END}"));
}

#[test]
fn a_fully_weighted_map_moves_exactly_with_the_skin() {
    let (mut e, arm) = bending_arm();
    let frames = [BEND_END / 2, BEND_END, END];
    let want = skinned(&mut e, arm, &frames);
    assert!(
        apart(&want[0], &want[2]) > 0.3,
        "the skin moves a lot as it bends"
    );
    let item = e.scene.item_mut(arm).unwrap();
    let all: Vec<u32> = (0..item.mesh.vertices.len() as u32).collect();
    physics_cloth::set_weights(&mut item.mesh, physics_cloth_follow::FOLLOW_MAP, &all, true);
    follow(&mut e, arm, 3.0, 0.3, &[]);
    for (k, &f) in frames.iter().enumerate() {
        let off = apart(&shown_at(&mut e, arm, f), &want[k]);
        assert!(off < 0.002, "frame {f}: on the skin, {off} m off");
    }
}

#[test]
fn a_soft_follow_lags_swings_past_and_settles() {
    let (mut e, arm) = bending_arm();
    // The forearm's tip: the point farthest along X at rest.
    let rest = &e.scene.item(arm).unwrap().mesh.vertices;
    let tip = (0..rest.len())
        .max_by(|&a, &b| rest[a].x.total_cmp(&rest[b].x))
        .unwrap();
    let frames: Vec<i64> = (BEND_END - 2..=END).collect();
    let want = skinned(&mut e, arm, &frames);
    follow(&mut e, arm, 1.5, 0.1, &[]);
    let mut worst = 0.0_f64;
    for (k, &f) in frames.iter().enumerate() {
        let got = shown_at(&mut e, arm, f);
        worst = worst.max(apart(&got, &want[k]));
        if f == BEND_END - 1 {
            let (g, w) = (got[tip], want[k][tip]);
            assert!(
                g.y > w.y + 0.02,
                "mid-bend it lags above the skin: {g:?} vs {w:?}"
            );
        }
    }
    assert!(worst > 0.1, "it swings well away from the skin: {worst}");
    let end = apart(&shown_at(&mut e, arm, END), want.last().unwrap());
    assert!(end < worst * 0.5, "and settles back: {end} of {worst}");
}

#[test]
fn points_out_of_the_follow_map_stay_free() {
    let (mut e, arm) = bending_arm();
    let want = skinned(&mut e, arm, &[END]).remove(0);
    // Only the upper arm (left of the elbow) is in the map.
    let mesh = &e.scene.item(arm).unwrap().mesh;
    let upper: Vec<u32> = (0..mesh.vertices.len() as u32)
        .filter(|&v| mesh.vertices[v as usize].x < 0.2)
        .collect();
    let item = e.scene.item_mut(arm).unwrap();
    physics_cloth::set_weights(&mut item.mesh, "Upper", &upper, true);
    follow(&mut e, arm, 60.0, 1.0, &["attr:followMap value:Upper"]);
    let got = shown_at(&mut e, arm, END);
    let (mut held, mut free) = (0.0_f64, 0.0_f64);
    for (v, (g, w)) in got.iter().zip(&want).enumerate() {
        if upper.contains(&(v as u32)) {
            held = held.max(g.distance(*w));
        } else {
            free = free.max(g.distance(*w));
        }
    }
    assert!(held < 0.05, "the mapped points keep to the skin: {held}");
    assert!(free > 0.2, "the forearm doesn't bend with it: {free}");
}

#[test]
fn a_solid_on_the_arm_follows_its_skin() {
    let (mut e, arm) = bending_arm();
    let want = skinned(&mut e, arm, &[END]).remove(0);
    follow(
        &mut e,
        arm,
        20.0,
        1.0,
        &[
            "attr:solid value:true",
            "attr:tetSize value:0.1",
            "attr:method value:vbd",
        ],
    );
    let got = shown_at(&mut e, arm, END);
    let off = apart(&got, &want);
    assert!(off < 0.05, "the solid's skin keeps to the arm: {off}");
}

#[test]
fn follow_settings_undo_check_query_and_save() {
    let (mut e, arm) = bending_arm();
    ok(&mut e, &format!("operandi.physics.cloth.make item:{arm}"));
    let version = scene_features::version_of("follow_cloth").expect("a feature");
    let plain: Value = serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(
        !plain.to_string().contains("followMap") && !plain.to_string().contains("\"follow\""),
        "the default is left out"
    );
    for set in [
        "attr:follow value:true",
        "attr:followFrequency value:5",
        "attr:followDamping value:0.8",
        "attr:followMap value:Belly",
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.cloth.set item:{arm} {set}"),
        );
    }
    let q = answer(&mut e, "operandi.physics.query");
    let f = &q["cloths"][0]["followAnimation"];
    assert_eq!(f["follow"], true);
    assert_eq!(f["followFrequency"], 5.0);
    assert_eq!(f["followDamping"], 0.8);
    assert_eq!(f["followMap"], "Belly");
    for bad in [
        "attr:followFrequency value:-1",
        "attr:followDamping value:11",
        "attr:followMap value:",
    ] {
        let why = err(
            &mut e,
            &format!("operandi.physics.cloth.set item:{arm} {bad}"),
        );
        assert!(why.contains("Follow"), "{bad}: {why}");
    }
    let saved = persistence::encode(&e.scene).unwrap();
    let json: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(json["version"], version);
    let back = persistence::decode(&saved).unwrap();
    let c = back.item(arm).unwrap().cloth().unwrap();
    assert_eq!(c, e.scene.item(arm).unwrap().cloth().unwrap());
    e.dispatch(Command::Undo).unwrap();
    let c = e.scene.item(arm).unwrap().cloth().unwrap().clone();
    assert_eq!(c.follow.map, physics_cloth_follow::FOLLOW_MAP);
    assert!(c.follow.on);
}

/// A 40 cm solid box with a 12 cm bone box inside, the bone parented
/// to a locator keyed 0.5 m along X over frames 1 to 12.
fn boned_solid() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    let add = |e: &mut Editor, name: &str, size: f64| {
        e.dispatch(Command::NewMesh).unwrap();
        let item = e.scene.active_mut().unwrap();
        item.name = name.into();
        item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(size))
            .unwrap()
            .into();
        item.transform.translation = DVec3::new(0., 1., 0.);
        item.id
    };
    let flesh = add(&mut e, "Flesh", 0.4);
    let bone = add(&mut e, "Bone", 0.12);
    for (frame, x) in [(1, 0.0), (12, 0.5)] {
        ok(
            &mut e,
            &format!("operandi.key.add channel:{bone}:pos.X frame:{frame} value:{x}"),
        );
    }
    ok(
        &mut e,
        &format!("operandi.physics.cloth.make item:{flesh} preset:solidBody"),
    );
    for set in [
        "attr:tetSize value:0.08".to_string(),
        "attr:follow value:true".to_string(),
        "attr:followFrequency value:0".to_string(),
        format!("attr:followBones value:{bone}"),
        "attr:gravityScale value:0".to_string(),
        "attr:drag value:0".to_string(),
        "attr:dragAlong value:0".to_string(),
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.cloth.set item:{flesh} {set}"),
        );
    }
    (e, flesh, bone)
}

#[test]
fn a_bone_inside_carries_the_flesh_round_it() {
    let (mut e, flesh, _) = boned_solid();
    ok(&mut e, "operandi.physics.simulate frame:60");
    let mean_x = |p: &[DVec3]| p.iter().map(|q| q.x).sum::<f64>() / p.len() as f64;
    let start = mean_x(&shown_at(&mut e, flesh, 1));
    let end = mean_x(&shown_at(&mut e, flesh, 60));
    assert!(start.abs() < 1e-3, "starts where it is: {start}");
    assert!(
        (end - 0.5).abs() < 0.05,
        "the bone took the flesh along: {end}"
    );
}

#[test]
fn follow_bones_set_list_and_clear() {
    let (mut e, flesh, bone) = boned_solid();
    let q = answer(&mut e, "operandi.physics.query");
    assert_eq!(
        q["cloths"][0]["followAnimation"]["followBones"],
        serde_json::json!([bone])
    );
    ok(
        &mut e,
        &format!("operandi.physics.cloth.set item:{flesh} attr:followBoneMargin value:0.02"),
    );
    let why = err(
        &mut e,
        &format!("operandi.physics.cloth.set item:{flesh} attr:followBones value:x"),
    );
    assert!(why.contains("item ids"), "{why}");
    ok(
        &mut e,
        &format!("operandi.physics.cloth.set item:{flesh} attr:followBones value:null"),
    );
    let c = e.scene.item(flesh).unwrap().cloth().unwrap();
    assert!(c.follow.bones.is_empty() && c.follow.bone_margin == 0.02);
}

/// A 30 x 16 x 16 cm solid with a Muscle along its middle, its ends on
/// two empty meshes, its tension keyed from 0 at frame 1 to 1.5 at
/// frame 10. Returns the editor, the flesh and the muscle.
fn tensing_muscle() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    let add = |e: &mut Editor, name: &str, at: DVec3| {
        e.dispatch(Command::NewMesh).unwrap();
        let item = e.scene.active_mut().unwrap();
        item.name = name.into();
        item.transform.translation = at;
        item.id
    };
    let flesh = add(&mut e, "Flesh", DVec3::new(0., 1., 0.));
    let item = e.scene.item_mut(flesh).unwrap();
    let box_ = primitive::segmented_cube(DVec3::ZERO, DVec3::new(0.3, 0.16, 0.16), [6, 4, 4]);
    item.mesh = box_.unwrap().into();
    let start = add(&mut e, "Start", DVec3::new(-0.13, 1., 0.));
    let end = add(&mut e, "End", DVec3::new(0.13, 1., 0.));
    ok(
        &mut e,
        &format!("operandi.muscle.add start:{start} end:{end}"),
    );
    let muscle = last(&e);
    for (frame, v) in [(1, 0.0), (10, 1.5)] {
        ok(
            &mut e,
            &format!("operandi.key.add channel:{muscle}:muscleTension frame:{frame} value:{v}"),
        );
    }
    ok(
        &mut e,
        &format!("operandi.physics.cloth.make item:{flesh} preset:solidBody"),
    );
    for set in [
        "attr:tetSize value:0.04".to_string(),
        "attr:follow value:true".to_string(),
        "attr:followFrequency value:0".to_string(),
        format!("attr:followBones value:{muscle}"),
        "attr:followBoneMargin value:0.01".to_string(),
        "attr:gravityScale value:0".to_string(),
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.cloth.set item:{flesh} {set}"),
        );
    }
    (e, flesh, muscle)
}

#[test]
fn a_muscle_as_a_bone_swells_the_flesh_round_it() {
    // How far the top middle of the flesh rises as the muscle tenses,
    // and how far its far end moves.
    let rise = |bones: bool| {
        let (mut e, flesh, _) = tensing_muscle();
        if !bones {
            ok(
                &mut e,
                &format!("operandi.physics.cloth.set item:{flesh} attr:followBones value:none"),
            );
        }
        ok(&mut e, "operandi.physics.simulate frame:20");
        let rest = shown_at(&mut e, flesh, 1);
        let tensed = shown_at(&mut e, flesh, 20);
        let up = |p: &DVec3| p.y - p.x.abs() - p.z.abs();
        let top = (0..rest.len()).max_by(|&a, &b| up(&rest[a]).total_cmp(&up(&rest[b])));
        let end = (0..rest.len()).max_by(|&a, &b| rest[a].x.total_cmp(&rest[b].x));
        let (top, end) = (top.unwrap(), end.unwrap());
        (
            tensed[top].y - rest[top].y,
            (tensed[end] - rest[end]).length(),
        )
    };
    let (swell, end) = rise(true);
    assert!(swell > 0.005, "the muscle pushed the top out: {swell}");
    assert!(end < swell, "the far end moves less: {end}");
    let (still, _) = rise(false);
    assert!(
        still.abs() < 0.001,
        "without the muscle as a bone it stays: {still}"
    );
}

/// A flat 60 cm sheet of 6 x 6 quads, facing up.
fn sheet() -> Mesh {
    const N: usize = 6;
    let at = |i: usize, k: usize| DVec3::new(i as f64 * 0.1 - 0.3, 0., k as f64 * 0.1 - 0.3);
    let vertices = (0..=N)
        .flat_map(|k| (0..=N).map(move |i| at(i, k)))
        .collect();
    let face = |vertices| Face {
        vertices,
        uv: None,
        material: "m".into(),
        smooth: false,
        part: None,
        material_label: None,
    };
    let id = |i: usize, k: usize| (k * (N + 1) + i) as u32;
    let faces: Vec<Face> = (0..N)
        .flat_map(|k| (0..N).map(move |i| (i, k)))
        .map(|(i, k)| face(vec![id(i, k), id(i, k + 1), id(i + 1, k + 1), id(i + 1, k)]))
        .collect();
    Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
}

/// The sheet as cloth, its item keyed 20 cm along X and 10 cm up over
/// frames 1 to 10, with Follow Slide `slide`. Returns how far its
/// points moved along X and up by frame 30, on average.
fn slid_sheet(slide: f64) -> (f64, f64) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let id = last(&e);
    e.scene.item_mut(id).unwrap().mesh = sheet().into();
    for (frame, x, y) in [(1, 0.0, 1.0), (10, 0.2, 1.1)] {
        for (axis, v) in [("X", x), ("Y", y)] {
            ok(
                &mut e,
                &format!("operandi.key.add channel:{id}:pos.{axis} frame:{frame} value:{v}"),
            );
        }
    }
    ok(&mut e, &format!("operandi.physics.cloth.make item:{id}"));
    for set in [
        "attr:follow value:true".to_string(),
        "attr:followFrequency value:15".to_string(),
        "attr:followDamping value:1".to_string(),
        format!("attr:followSlide value:{slide}"),
        "attr:gravityScale value:0".to_string(),
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.cloth.set item:{id} {set}"),
        );
    }
    ok(&mut e, "operandi.physics.simulate frame:30");
    let rest = shown_at(&mut e, id, 1);
    let end = shown_at(&mut e, id, 30);
    let moved: DVec3 = end.iter().zip(&rest).map(|(e, r)| *e - *r).sum();
    let moved = moved / rest.len() as f64;
    (moved.x, moved.y)
}

#[test]
fn a_sliding_skin_rides_up_with_its_surface_but_slides_along_it() {
    let (along, up) = slid_sheet(0.0);
    assert!(
        (along - 0.2).abs() < 0.02 && (up - 0.1).abs() < 0.01,
        "{along} {up}"
    );
    let (along, up) = slid_sheet(1.0);
    assert!(
        (up - 0.1).abs() < 0.01,
        "it rides up with the surface: {up}"
    );
    assert!(
        along.abs() < 0.03,
        "it slides instead of moving along: {along}"
    );
    let (mut e, id) = bending_arm();
    ok(&mut e, &format!("operandi.physics.cloth.make item:{id}"));
    let set = format!("operandi.physics.cloth.set item:{id} attr:followSlide value:");
    assert!(err(&mut e, &format!("{set}1.5")).contains("between 0 and 1"));
    ok(&mut e, &format!("{set}0.4"));
    let shown = answer(&mut e, "operandi.physics.query");
    assert_eq!(shown["cloths"][0]["followAnimation"]["followSlide"], 0.4);
}

#[test]
fn a_tensed_muscles_fibres_gather_the_flesh_toward_its_middle() {
    // The mean distance from the muscle's middle, along it, of the
    // flesh's points beside the muscle, once tensed.
    let gathered = |fibres: f64| {
        let (mut e, flesh, _) = tensing_muscle();
        ok(
            &mut e,
            &format!("operandi.physics.cloth.set item:{flesh} attr:followFibres value:{fibres}"),
        );
        ok(&mut e, "operandi.physics.simulate frame:20");
        let rest = shown_at(&mut e, flesh, 1);
        let tensed = shown_at(&mut e, flesh, 20);
        let beside: Vec<usize> = (0..rest.len())
            .filter(|&i| rest[i].x.abs() < 0.12 && rest[i].x.abs() > 0.03)
            .collect();
        beside.iter().map(|&i| tensed[i].x.abs()).sum::<f64>() / beside.len() as f64
    };
    let (loose, fired) = (gathered(0.0), gathered(0.5));
    assert!(
        fired < loose - 0.002,
        "the fibres drew it in: {fired} vs {loose}"
    );
    let (mut e, flesh, _) = tensing_muscle();
    let set = format!("operandi.physics.cloth.set item:{flesh} attr:followFibres value:");
    assert!(err(&mut e, &format!("{set}0.95")).contains("between 0 and 0.9"));
}

/// A body sheet keyed 20 cm along X and 10 cm up over frames 1 to 10,
/// following its animation, and a skin sheet 2 cm over it following the
/// body's simulated surface with Follow Slide `slide`. Returns how far
/// the skin's points moved along X and up by frame 30, on average.
fn skin_over_body(slide: f64) -> (f64, f64) {
    let mut e = Editor::default();
    let sheet_at = |e: &mut Editor, y: f64| {
        e.scene.new_mesh().unwrap();
        let id = last(e);
        let item = e.scene.item_mut(id).unwrap();
        item.mesh = sheet().into();
        item.transform.translation = DVec3::new(0., y, 0.);
        id
    };
    let body = sheet_at(&mut e, 1.0);
    let skin = sheet_at(&mut e, 1.02);
    for (frame, x, y) in [(1, 0.0, 1.0), (10, 0.2, 1.1)] {
        for (axis, v) in [("X", x), ("Y", y)] {
            ok(
                &mut e,
                &format!("operandi.key.add channel:{body}:pos.{axis} frame:{frame} value:{v}"),
            );
        }
    }
    for (id, more) in [
        (body, vec!["attr:followFrequency value:30".to_string()]),
        (
            skin,
            vec![
                "attr:followFrequency value:15".to_string(),
                format!("attr:followSurface value:{body}"),
                format!("attr:followSlide value:{slide}"),
            ],
        ),
    ] {
        ok(&mut e, &format!("operandi.physics.cloth.make item:{id}"));
        let mut sets = vec![
            "attr:follow value:true".to_string(),
            "attr:followDamping value:1".to_string(),
            "attr:gravityScale value:0".to_string(),
            "attr:collide value:false".to_string(),
        ];
        sets.extend(more);
        for set in sets {
            ok(
                &mut e,
                &format!("operandi.physics.cloth.set item:{id} {set}"),
            );
        }
    }
    ok(&mut e, "operandi.physics.simulate frame:30");
    let rest = shown_at(&mut e, skin, 1);
    let end = shown_at(&mut e, skin, 30);
    let moved: DVec3 = end.iter().zip(&rest).map(|(e, r)| *e - *r).sum();
    let moved = moved / rest.len() as f64;
    (moved.x, moved.y)
}

#[test]
fn a_skin_follows_a_simulated_body_and_slides_over_it() {
    let (along, up) = skin_over_body(0.0);
    assert!(
        (along - 0.2).abs() < 0.02 && (up - 0.1).abs() < 0.01,
        "it goes with the body: {along} {up}"
    );
    let (along, up) = skin_over_body(1.0);
    assert!((up - 0.1).abs() < 0.01, "it rides up with the body: {up}");
    assert!(along.abs() < 0.03, "it slides over it: {along}");
}
