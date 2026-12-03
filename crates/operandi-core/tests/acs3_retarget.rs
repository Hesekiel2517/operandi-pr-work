//! ACS3 port phase 3 (`acs3_retarget.rs`, `acs3_presets.rs`, the BVH
//! reader): retargeting another skeleton's motion onto an ACS3 Biped, and
//! Guide, Pose and Action presets.
use glam::{DMat4, DQuat, DVec3};
use operandi_core::anim_curve::Curve;
use operandi_core::animation::{AnimChannel, ChannelKey};
use operandi_core::character_rig::CharacterRig;
use operandi_core::locator::LocatorKind;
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

fn rig(e: &Editor) -> CharacterRig {
    e.scene.character_rigs().last().expect("a rig").clone()
}

fn posed(e: &Editor, id: u64) -> DMat4 {
    rig_commands::evaluated_world(&e.scene, id)
}

fn rot(m: DMat4) -> DQuat {
    m.to_scale_rotation_translation().1
}

fn same_turn(a: DQuat, b: DQuat, tol: f64) {
    assert!(a.dot(b).abs() > 1. - tol, "{a} vs {b}");
}

fn built() -> Editor {
    let mut e = Editor::default();
    ok(&mut e, "operandi.acs.rigAdd height:2");
    ok(&mut e, "operandi.acs.build");
    ok(&mut e, "operandi.acs.context context:animate");
    e
}

fn temp(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("operandi-acs3-retarget-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(name)
}

/// A source skeleton with Mixamo's names, its joints where the rig's
/// controllers are (unturned), off to the side by `side_by` in X.
fn mixamo_source(e: &mut Editor, side_by: f64) -> (u64, Vec<(String, u64)>) {
    let r = rig(e);
    let parts = [
        ("mixamorig:Hips", "spine.C.root", None),
        ("mixamorig:Spine", "spine.C.vertebra1", Some(0)),
        ("mixamorig:Spine1", "spine.C.chest", Some(1)),
        ("mixamorig:Spine2", "spine.C.chest", Some(2)),
        ("mixamorig:Neck", "neck.C.seg1", Some(3)),
        ("mixamorig:Head", "head.C.base", Some(4)),
        ("mixamorig:LeftShoulder", "shoulder.L.base", Some(3)),
        ("mixamorig:LeftArm", "arm.L.arm", Some(6)),
        ("mixamorig:LeftForeArm", "arm.L.forearm", Some(7)),
        ("mixamorig:LeftHand", "arm.L.hand", Some(8)),
        ("mixamorig:LeftHandIndex1", "index.L.seg1", Some(9)),
        ("mixamorig:LeftHandIndex2", "index.L.seg2", Some(10)),
        ("mixamorig:LeftUpLeg", "leg.L.thigh", Some(0)),
        ("mixamorig:LeftLeg", "leg.L.shin", Some(12)),
        ("mixamorig:LeftFoot", "leg.L.foot", Some(13)),
    ];
    let mut ids: Vec<u64> = Vec::new();
    let mut out = Vec::new();
    for (name, at_joint, parent) in parts {
        let joint = r.joint(at_joint).unwrap_or_else(|| panic!("{at_joint}"));
        let world = e.scene.world_matrix(joint).unwrap().w_axis.truncate() + DVec3::X * side_by;
        let parent = parent.map(|p: usize| ids[p]);
        let id = skeleton::add_joint(&mut e.scene, parent, world, name.into()).unwrap();
        ids.push(id);
        out.push((name.to_string(), id));
    }
    (ids[0], out)
}

fn source(names: &[(String, u64)], name: &str) -> u64 {
    names.iter().find(|(n, _)| n == name).unwrap().1
}

/// Keys item `id`'s channel `name` at frames `keys`.
fn key(e: &mut Editor, id: u64, name: &str, keys: &[(i64, f64)]) {
    let rate = e.scene.time.rate;
    let mut curve = Curve::default();
    for (f, v) in keys {
        curve.set(rate.tick_of(*f), *v);
    }
    let k = ChannelKey::new(id, name);
    let rest = animation::read(&e.scene, &k).unwrap();
    e.scene
        .animation
        .channels
        .insert(k, AnimChannel { curve, rest });
}

fn at_frame(e: &mut Editor, f: i64) {
    let t = e.scene.time.rate.tick_of(f);
    e.set_current_time(t, false).unwrap();
}

#[test]
fn auto_link_matches_mixamo_names_by_acs3s_map() {
    let mut e = built();
    let (root, names) = mixamo_source(&mut e, 1.5);
    ok(&mut e, &format!("operandi.acs.retargetInit source:{root}"));
    let r = rig(&e).retarget.expect("retargeting");
    assert_eq!(r.source, root);
    let link = |role: &str| r.source_of(role);
    assert_eq!(link("root.C.main"), Some(root));
    assert_eq!(
        link("arm.L.forearm"),
        Some(source(&names, "mixamorig:LeftForeArm"))
    );
    assert_eq!(
        link("leg.L.shin"),
        Some(source(&names, "mixamorig:LeftLeg"))
    );
    assert_eq!(
        link("index.L.seg2"),
        Some(source(&names, "mixamorig:LeftHandIndex2"))
    );
    // ACS3's order: Upper (its chest) takes Spine2 before anything else.
    assert_eq!(
        link("spine.C.upper"),
        Some(source(&names, "mixamorig:Spine2"))
    );
    assert_eq!(link("head.C.base"), Some(source(&names, "mixamorig:Head")));
    // A controller the source has no joint for stays unlinked.
    assert_eq!(link("arm.R.forearm"), None);
    // The query reports it.
    let q: Value = serde_json::from_str(
        &command_line::run_line(&mut e, "operandi.acs.query")
            .unwrap()
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    let rt = &q["rigs"][0]["retarget"];
    assert_eq!(rt["source"], root);
    assert_eq!(rt["sourceName"], "mixamorig:Hips");
    assert!(rt["links"].as_array().unwrap().len() >= 12);
    // Undo forgets it.
    e.dispatch(Command::Undo).unwrap();
    assert!(rig(&e).retarget.is_none());
}

#[test]
fn retargeting_needs_a_built_rig_and_a_source_outside_it() {
    let mut e = Editor::default();
    ok(&mut e, "operandi.acs.rigAdd");
    let msg = err(&mut e, "operandi.acs.retargetInit source:1");
    assert!(msg.contains("Build Skeleton"), "{msg}");
    let mut e = built();
    let r = rig(&e);
    let msg = err(
        &mut e,
        &format!(
            "operandi.acs.retargetInit source:{}",
            r.root_joint().unwrap()
        ),
    );
    assert!(msg.contains("not this rig"), "{msg}");
    let msg = err(&mut e, "operandi.acs.retargetBake");
    assert!(msg.contains("source skeleton"), "{msg}");
}

#[test]
fn bake_turns_the_controllers_as_the_source_turns() {
    let mut e = built();
    let (root, names) = mixamo_source(&mut e, 1.5);
    ok(&mut e, &format!("operandi.acs.retargetInit source:{root}"));
    let r = rig(&e);
    let forearm = r.controller("arm.L.forearm").unwrap();
    let thigh = r.controller("leg.L.thigh").unwrap();
    let rest_forearm = rot(posed(&e, forearm));
    let rest_thigh = rot(posed(&e, thigh));
    // The source's left forearm turns 90° about world Y by frame 10, its
    // thigh 40° about X; its hips walk 0.5 m forward.
    let src_forearm = source(&names, "mixamorig:LeftForeArm");
    key(
        &mut e,
        src_forearm,
        "rot.Y",
        &[(0, 0.), (10, std::f64::consts::FRAC_PI_2)],
    );
    let src_thigh = source(&names, "mixamorig:LeftUpLeg");
    key(&mut e, src_thigh, "rot.X", &[(0, 0.), (10, 0.7)]);
    let hips_z = e.scene.item(root).unwrap().transform.translation.z;
    key(&mut e, root, "pos.Z", &[(0, hips_z), (10, hips_z + 0.5)]);
    let hips_joint = r.joint("spine.C.root").unwrap();
    let rest_hips = posed(&e, hips_joint).w_axis.truncate();
    ok(&mut e, "operandi.acs.retargetBake from:0 to:10");
    // Arms and legs are in FK now.
    for limb in ["arm.L", "leg.L"] {
        let l = acs3_ikfk::parse_limb(limb).unwrap();
        assert_eq!(acs3_ikfk::amount(&e.scene, &rig(&e), l), Some(0.));
    }
    at_frame(&mut e, 0);
    same_turn(rot(posed(&e, forearm)), rest_forearm, 1e-9);
    at_frame(&mut e, 10);
    let want = DQuat::from_rotation_y(std::f64::consts::FRAC_PI_2) * rest_forearm;
    same_turn(rot(posed(&e, forearm)), want, 1e-6);
    let want = DQuat::from_rotation_x(0.7) * rest_thigh;
    same_turn(rot(posed(&e, thigh)), want, 1e-6);
    // The hips moved with the source's (both stand at the same height, so
    // the scale is 1).
    let hips = posed(&e, hips_joint).w_axis.truncate();
    assert!(
        hips.distance(rest_hips + DVec3::Z * 0.5) < 1e-6,
        "{hips} {rest_hips}"
    );
    // Keys: rotation on the forearm, position only on the Root.
    let has = |id: u64, n: &str| {
        e.scene
            .animation
            .channels
            .contains_key(&ChannelKey::new(id, n))
    };
    assert!(has(forearm, "rot.Y"));
    assert!(!has(forearm, "pos.X"));
    assert!(has(r.controller("root.C.main").unwrap(), "pos.Z"));
    let frames = e.scene.animation.channels[&ChannelKey::new(forearm, "rot.X")]
        .curve
        .keys
        .len();
    assert_eq!(frames, 11);
    // One undo step puts everything back.
    e.dispatch(Command::Undo).unwrap();
    assert!(
        !e.scene
            .animation
            .channels
            .contains_key(&ChannelKey::new(forearm, "rot.Y"))
    );
}

#[test]
fn finger_hinges_turn_about_their_own_x_only() {
    let mut e = built();
    let (root, names) = mixamo_source(&mut e, 1.5);
    ok(&mut e, &format!("operandi.acs.retargetInit source:{root}"));
    let r = rig(&e);
    let seg2 = r.controller("index.L.seg2").unwrap();
    let src = source(&names, "mixamorig:LeftHandIndex2");
    key(&mut e, src, "rot.Z", &[(0, 0.), (5, 0.6)]);
    key(&mut e, src, "rot.Y", &[(0, 0.), (5, 0.4)]);
    let rest_local = e.scene.item(seg2).unwrap().transform.rotation_quat();
    ok(&mut e, "operandi.acs.retargetBake from:0 to:5");
    at_frame(&mut e, 5);
    let local = e.scene.item(seg2).unwrap().transform.rotation_quat();
    let (axis, angle) = (rest_local.inverse() * local).to_axis_angle();
    assert!(
        angle.abs() < 1e-9 || axis.cross(DVec3::X).length() < 1e-6,
        "{axis} {angle}"
    );
}

#[test]
fn links_can_be_set_cleared_saved_and_loaded() {
    let mut e = built();
    let (root, names) = mixamo_source(&mut e, 1.5);
    ok(
        &mut e,
        &format!("operandi.acs.retargetInit source:{root} autoLink:false"),
    );
    assert!(rig(&e).retarget.unwrap().links.is_empty());
    let hand = source(&names, "mixamorig:LeftHand");
    ok(
        &mut e,
        &format!("operandi.acs.retargetLink controller:arm.L.forearm source:{hand}"),
    );
    // A source joint drives one controller: linking it again moves it.
    ok(
        &mut e,
        &format!("operandi.acs.retargetLink controller:arm.L.hand source:{hand}"),
    );
    let r = rig(&e).retarget.unwrap();
    assert_eq!(r.source_of("arm.L.hand"), Some(hand));
    assert_eq!(r.source_of("arm.L.forearm"), None);
    ok(
        &mut e,
        "operandi.acs.retargetLink controller:arm.L.hand source:none",
    );
    assert!(rig(&e).retarget.unwrap().links.is_empty());
    let msg = err(
        &mut e,
        "operandi.acs.retargetLink controller:arm.L.panel source:1",
    );
    assert!(msg.contains("can't take a link"), "{msg}");
    // Map files carry links by name.
    ok(&mut e, "operandi.acs.retargetAutoLink");
    let file = temp("map.json");
    ok(
        &mut e,
        &format!(
            "operandi.acs.retargetMapSave filename:\"{}\"",
            file.display()
        ),
    );
    ok(&mut e, "operandi.acs.retargetClearLinks");
    assert!(rig(&e).retarget.unwrap().links.is_empty());
    ok(
        &mut e,
        &format!(
            "operandi.acs.retargetMapLoad filename:\"{}\"",
            file.display()
        ),
    );
    let r = rig(&e).retarget.unwrap();
    assert_eq!(r.source_of("arm.L.hand"), Some(hand));
    assert_eq!(r.source_of("root.C.main"), Some(root));
    ok(&mut e, "operandi.acs.retargetCleanUp");
    assert!(rig(&e).retarget.is_none());
}

#[test]
fn reduce_keys_drops_keys_the_curve_does_not_need() {
    let mut e = built();
    let (root, names) = mixamo_source(&mut e, 1.5);
    ok(&mut e, &format!("operandi.acs.retargetInit source:{root}"));
    let src = source(&names, "mixamorig:LeftForeArm");
    // A steady turn: every in-between key is on the line.
    key(&mut e, src, "rot.Y", &[(0, 0.), (20, 0.)]);
    ok(&mut e, "operandi.acs.retargetBake from:0 to:20");
    let forearm = rig(&e).controller("arm.L.forearm").unwrap();
    let k = ChannelKey::new(forearm, "rot.Y");
    assert_eq!(e.scene.animation.channels[&k].curve.keys.len(), 21);
    ok(&mut e, "operandi.acs.retargetReduceKeys");
    assert_eq!(e.scene.animation.channels[&k].curve.keys.len(), 2);
}

#[test]
fn retargeting_saves_as_native_87() {
    let mut e = built();
    let (root, _) = mixamo_source(&mut e, 1.5);
    ok(&mut e, &format!("operandi.acs.retargetInit source:{root}"));
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 87);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.character_rigs(), e.scene.character_rigs());
    let mut old = doc.clone();
    old["version"] = 85.into();
    let msg = persistence::decode(&serde_json::to_vec(&old).unwrap()).unwrap_err();
    assert!(msg.contains("version 87"), "{msg}");
}

/// A short BVH walk with Mixamo-style (no prefix) names: the left leg
/// swings forward.
const BVH: &str = "HIERARCHY
ROOT Hips
{
  OFFSET 0 100 0
  CHANNELS 6 Xposition Yposition Zposition Zrotation Xrotation Yrotation
  JOINT LeftUpLeg
  {
    OFFSET 10 -5 0
    CHANNELS 3 Zrotation Xrotation Yrotation
    JOINT LeftLeg
    {
      OFFSET 0 -45 0
      CHANNELS 3 Zrotation Xrotation Yrotation
      End Site
      {
        OFFSET 0 -45 0
      }
    }
  }
}
MOTION
Frames: 3
Frame Time: 0.0416667
0 100 0 0 0 0 0 0 0 0 0 0
0 100 0 0 0 0 0 -30 0 0 0 0
0 100 0 0 0 0 0 -60 0 0 0 0
";

#[test]
fn a_bvh_walk_imports_as_keyed_joints_and_retargets() {
    let file = temp("walk.bvh");
    std::fs::write(&file, BVH).unwrap();
    let imported = interchange::import(&file).unwrap();
    let mut e = built();
    let before: Vec<u64> = e.scene.items.iter().map(|i| i.id).collect();
    e.dispatch(Command::LoadPreset {
        preset: Box::new(preset::Preset {
            header: preset::PresetHeader {
                kind: preset::PresetKind::Assembly,
                thumbnail: None,
                source: None,
            },
            scene: imported.scene,
        }),
        group: None,
    })
    .unwrap();
    let hips = e
        .scene
        .items
        .iter()
        .find(|i| !before.contains(&i.id) && i.name == "Hips")
        .map(|i| i.id)
        .expect("Hips came in");
    assert_eq!(
        e.scene.item(hips).unwrap().locator,
        Some(LocatorKind::Joint)
    );
    ok(&mut e, &format!("operandi.acs.retargetInit source:{hips}"));
    let r = rig(&e);
    let thigh = r.controller("leg.L.thigh").unwrap();
    assert!(
        r.retarget
            .as_ref()
            .unwrap()
            .source_of("leg.L.thigh")
            .is_some()
    );
    let rest = rot(posed(&e, thigh));
    ok(&mut e, "operandi.acs.retargetBake from:0 to:2");
    at_frame(&mut e, 2);
    let want = DQuat::from_rotation_x((-60f64).to_radians()) * rest;
    same_turn(rot(posed(&e, thigh)), want, 1e-6);
}

#[test]
fn a_guide_preset_puts_the_guides_back() {
    let mut e = Editor::default();
    ok(&mut e, "operandi.acs.rigAdd height:2");
    let r = rig(&e);
    let knee = r.guide("leg.L.shin").unwrap();
    let rest = e.scene.world_matrix(knee).unwrap().w_axis.truncate();
    let file = temp("guide.rigpreset");
    ok(
        &mut e,
        &format!(
            "operandi.acs.presetSave kind:guide filename:\"{}\"",
            file.display()
        ),
    );
    ok(
        &mut e,
        &format!("operandi.acs.guideMove guide:{knee} position:0.3,0.6,0.2"),
    );
    assert!(
        e.scene
            .world_matrix(knee)
            .unwrap()
            .w_axis
            .truncate()
            .distance(rest)
            > 0.01
    );
    ok(
        &mut e,
        &format!("operandi.acs.presetLoad filename:\"{}\"", file.display()),
    );
    assert!(
        e.scene
            .world_matrix(knee)
            .unwrap()
            .w_axis
            .truncate()
            .distance(rest)
            < 1e-9
    );
    assert_eq!(rig(&e).reference_size, 2.);
    // A file that isn't a preset is refused.
    let junk = temp("junk.rigpreset");
    std::fs::write(&junk, "{}").unwrap();
    let msg = err(
        &mut e,
        &format!("operandi.acs.presetLoad filename:\"{}\"", junk.display()),
    );
    assert!(msg.contains("Not an Auto Rig preset"), "{msg}");
}

#[test]
fn a_one_sided_pose_mirrors_onto_the_other_side() {
    let mut e = built();
    let r = rig(&e);
    let (left, right) = (
        r.controller("arm.L.forearm").unwrap(),
        r.controller("arm.R.forearm").unwrap(),
    );
    let rest_left = rot(posed(&e, left));
    let rest_right = rot(posed(&e, right));
    // Turn the left forearm, save a pose of it alone.
    ok(
        &mut e,
        "operandi.acs.controllerTurn controller:arm.L.forearm axis:0,1,0 angle:0.5",
    );
    let turned = rot(posed(&e, left));
    e.scene.select_item(Some(left));
    let file = temp("pose.rigpreset");
    ok(
        &mut e,
        &format!(
            "operandi.acs.presetSave kind:pose filename:\"{}\"",
            file.display()
        ),
    );
    let saved: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved["kind"], "pose");
    assert_eq!(saved["side"], "L");
    let values = saved["values"].as_object().unwrap();
    assert!(
        values.keys().all(|k| k.starts_with("arm.L.forearm:")),
        "{values:?}"
    );
    // Loaded onto the right forearm it lands mirrored: the right turns as
    // the mirror image of the left (X flipped).
    e.scene.select_item(Some(right));
    ok(
        &mut e,
        &format!("operandi.acs.presetLoad filename:\"{}\"", file.display()),
    );
    let mirror = |q: DQuat| DQuat::from_xyzw(q.x, -q.y, -q.z, q.w);
    let left_turn = turned * rest_left.inverse();
    let right_turn = rot(posed(&e, right)) * rest_right.inverse();
    same_turn(right_turn, mirror(left_turn), 1e-6);
    // ... and it is keyed at the current time.
    let k = ChannelKey::new(right, "rot.X");
    assert!(e.scene.animation.channels.contains_key(&k));
}

#[test]
fn an_action_preset_brings_the_curves_back() {
    let mut e = built();
    let r = rig(&e);
    let head = r.controller("head.C.base").unwrap();
    key(&mut e, head, "rot.Y", &[(0, 0.), (12, 0.8)]);
    let file = temp("action.rigpreset");
    ok(
        &mut e,
        &format!(
            "operandi.acs.presetSave kind:action filename:\"{}\"",
            file.display()
        ),
    );
    let k = ChannelKey::new(head, "rot.Y");
    let curve = e.scene.animation.channels[&k].curve.clone();
    e.scene.animation.channels.remove(&k);
    ok(
        &mut e,
        &format!("operandi.acs.presetLoad filename:\"{}\"", file.display()),
    );
    assert_eq!(e.scene.animation.channels[&k].curve, curve);
    e.dispatch(Command::Undo).unwrap();
    assert!(!e.scene.animation.channels.contains_key(&k));
}

#[test]
fn full_body_bake_puts_the_feet_where_the_sources_go() {
    let mut e = built();
    let (root, names) = mixamo_source(&mut e, 1.5);
    // The source's shin is 0.2 shorter than the rig's: turning its thigh
    // carries its foot less far than the rig's turns alone would, so the
    // rig's knee has to bend to keep up.
    let src_foot = source(&names, "mixamorig:LeftFoot");
    e.scene.item_mut(src_foot).unwrap().transform.translation.y += 0.2;
    ok(&mut e, &format!("operandi.acs.retargetInit source:{root}"));
    let r = rig(&e);
    let foot = r.controller("leg.L.foot").unwrap();
    let rest_foot = posed(&e, foot);
    let src_thigh = source(&names, "mixamorig:LeftUpLeg");
    key(&mut e, src_thigh, "rot.X", &[(0, 0.), (4, 0.6)]);
    let foot_at = |e: &mut Editor, how: &str| {
        ok(
            e,
            &format!("operandi.acs.retargetBake from:0 to:4 solve:{how}"),
        );
        at_frame(e, 4);
        let at = posed(e, foot);
        e.dispatch(Command::Undo).unwrap();
        at
    };
    let turned = foot_at(&mut e, "rotations");
    let reached = foot_at(&mut e, "fullBody");
    at_frame(&mut e, 4);
    let src_now = posed(&e, src_foot);
    at_frame(&mut e, 0);
    let src_rest = posed(&e, src_foot);
    // Scale is rig hip height over source hip height.
    let hips = r.joint("spine.C.root").unwrap();
    let ground = e.scene.world_matrix(r.root).unwrap().w_axis.y;
    let rig_h = posed(&e, hips).w_axis.y - ground;
    let src_h = posed(&e, root).w_axis.y;
    let want = rest_foot.w_axis.truncate()
        + (src_now.w_axis.truncate() - src_rest.w_axis.truncate()) * (rig_h / src_h);
    let got = reached.w_axis.truncate();
    assert!(got.distance(want) < 1e-4, "{got} vs {want}");
    assert!(
        turned.w_axis.truncate().distance(want) > 1e-2,
        "turns alone miss it"
    );
    // The foot keeps the turn its source has.
    same_turn(rot(reached), rot(turned), 1e-6);
    assert!(
        err(&mut e, "operandi.acs.retargetBake solve:magic").contains("fullBody"),
        "an unknown solve is refused"
    );
}
