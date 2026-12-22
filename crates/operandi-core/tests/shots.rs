//! The shot list (shots/): sequences, shots and takes, Looks on pass
//! groups, clips captured from keys, clip stacks compiled on entering a
//! shot, edits flowing back into a clip, CSV both ways, product matrices
//! and output names, undo and save/reopen at native version 180.
use glam::DVec3;
use operandi_core::anim_curve::{Curve, Key};
use operandi_core::animation::{AnimChannel, ChannelKey};
use operandi_core::shots::{shot_activate, shot_csv, shot_render};
use operandi_core::*;

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("a headless command line")
}
fn ok(e: &mut Editor, text: &str) {
    line(e, text).unwrap_or_else(|err| panic!("{text}: {err}"));
}
fn fails(e: &mut Editor, text: &str) -> String {
    line(e, text).expect_err(text)
}
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} vs {b}");
}

/// A mesh with pos.X keyed 0 at frame 0 and 10 at frame 10 (linear).
fn keyed() -> (Editor, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let a = e.scene.active().unwrap().id;
    e.scene
        .animation
        .channels
        .insert(ChannelKey::new(a, "pos.X"), ramp(&e, 0., 10.));
    (e, a)
}

fn ramp(e: &Editor, from: f64, to: f64) -> AnimChannel {
    let rate = e.scene.time.rate;
    let mut k0 = Key::new(rate.tick_of(0), from);
    let mut k1 = Key::new(rate.tick_of(10), to);
    k0.slope_out = anim_curve::Slope::Linear;
    k1.slope_in = anim_curve::Slope::Linear;
    AnimChannel {
        curve: Curve {
            keys: vec![k0, k1],
            ..Curve::default()
        },
        rest: 0.,
    }
}

fn x_at(e: &Editor, a: u64, frame: i64) -> f64 {
    let t = e.scene.time.rate.tick_of(frame);
    e.scene.animation.channels[&ChannelKey::new(a, "pos.X")]
        .curve
        .value_at(t)
}

fn shot_id(e: &Editor, code: &str) -> u64 {
    shot_args_find(e, code)
}
fn shot_args_find(e: &Editor, code: &str) -> u64 {
    operandi_core::shots::shot_args::find_shot(&e.scene, code).unwrap()
}
fn strip_ids(e: &Editor, code: &str) -> Vec<u64> {
    let s = shot_activate::shot(&e.scene, shot_id(e, code)).unwrap();
    s.current_take()
        .unwrap()
        .strips
        .iter()
        .map(|x| x.id)
        .collect()
}

#[test]
fn add_shots_with_codes_takes_and_sequences() {
    let mut e = Editor::default();
    ok(&mut e, "operandi.shot.add name:{Chair reveal} frames:1-120");
    ok(&mut e, "operandi.shot.add");
    let seqs = &e.scene.shots.sequences;
    assert_eq!(seqs.len(), 1);
    let codes: Vec<&str> = seqs[0].shots.iter().map(|s| s.code.as_str()).collect();
    assert_eq!(codes, ["SH010", "SH020"]);
    assert_eq!(seqs[0].shots[0].frames, Some((1, 120)));
    assert_eq!(seqs[0].shots[0].takes.len(), 1);
    // Codes are keys: no two shots share one.
    assert!(fails(&mut e, "operandi.shot.add code:SH010").contains("already"));
    ok(&mut e, "operandi.take.add shot:SH010");
    let sh = shot_activate::shot(&e.scene, shot_id(&e, "SH010")).unwrap();
    assert_eq!(sh.takes.len(), 2);
    assert_eq!(sh.active_take, sh.takes[1].id);
    assert!(fails(&mut e, "operandi.shot.set shot:SH010 frames:20-10").contains("before"));
    // Undo takes one step back at a time.
    e.dispatch(Command::Undo).unwrap();
    let sh = shot_activate::shot(&e.scene, shot_id(&e, "SH010")).unwrap();
    assert_eq!(sh.takes.len(), 1);
}

#[test]
fn capture_moves_keys_into_a_clip_and_entering_plays_it() {
    let (mut e, a) = keyed();
    ok(&mut e, "operandi.shot.add code:SH010");
    ok(
        &mut e,
        &format!("operandi.clip.capture items:{a} name:Slide"),
    );
    assert!(
        e.scene.animation.channels.is_empty(),
        "keys moved into the clip"
    );
    assert_eq!(e.scene.shots.clips.len(), 1);
    assert_eq!(strip_ids(&e, "SH010").len(), 1);
    ok(&mut e, "operandi.shot.enter shot:SH010");
    near(x_at(&e, a, 5), 5.);
    // The shot follows its strips: frames 0 to 10.
    assert_eq!(e.scene.time.rate.frame_at(e.scene.time.end), 10);
    ok(&mut e, "operandi.shot.leave");
    assert!(
        e.scene.animation.channels.is_empty(),
        "the scene's own animation is back"
    );
    // Undo of the leave enters again.
    e.dispatch(Command::Undo).unwrap();
    near(x_at(&e, a, 5), 5.);
}

#[test]
fn key_edits_in_a_plain_shot_go_back_into_the_clip() {
    let (mut e, a) = keyed();
    ok(&mut e, "operandi.shot.add code:SH010");
    ok(
        &mut e,
        &format!("operandi.clip.capture items:{a} name:Slide"),
    );
    let s = strip_ids(&e, "SH010")[0];
    ok(&mut e, &format!("operandi.strip.set strip:{s} start:100"));
    ok(&mut e, "operandi.shot.enter shot:SH010");
    near(x_at(&e, a, 105), 5.);
    // Key a new value at the result's last key (scene frame 110).
    let key = ChannelKey::new(a, "pos.X");
    ok(&mut e, "operandi.time.set frame:110");
    ok(
        &mut e,
        &format!("operandi.channel.setValues channels:{a}:pos.X values:20"),
    );
    ok(&mut e, &format!("operandi.key.set channels:{a}:pos.X"));
    let clip = &e.scene.shots.clips[0];
    let c = clip.channel(&key).unwrap();
    // Stored in clip time (frame 10), not scene time (frame 110).
    assert_eq!(e.scene.time.rate.frame_at(c.curve.keys[1].time), 10);
    near(c.curve.keys[1].value, 20.);
}

#[test]
fn stacks_blend_replace_add_and_weight() {
    let (mut e, a) = keyed();
    ok(&mut e, "operandi.shot.add code:SH010 frames:0-10");
    ok(
        &mut e,
        &format!("operandi.clip.capture items:{a} name:Slide"),
    );
    // A second clip: pos.X constant 100.
    let mut c = ramp(&e, 100., 100.);
    c.rest = 0.;
    e.scene
        .animation
        .channels
        .insert(ChannelKey::new(a, "pos.X"), c);
    ok(&mut e, &format!("operandi.clip.capture items:{a} name:Far"));
    let s = strip_ids(&e, "SH010");
    assert_eq!(s.len(), 2);
    ok(
        &mut e,
        &format!("operandi.strip.set strip:{} weight:0.5", s[1]),
    );
    ok(&mut e, "operandi.shot.enter shot:SH010");
    // Replace at 0.5: halfway between the ramp (5) and 100.
    near(x_at(&e, a, 5), 52.5);
    ok(
        &mut e,
        &format!("operandi.strip.set strip:{} mode:add weight:1", s[1]),
    );
    near(x_at(&e, a, 5), 105.);
    ok(
        &mut e,
        &format!("operandi.strip.set strip:{} mute:true", s[1]),
    );
    near(x_at(&e, a, 5), 5.);
}

#[test]
fn loops_offset_cycles_and_speed() {
    let (mut e, a) = keyed();
    ok(&mut e, "operandi.shot.add code:SH010 frames:0-30");
    ok(
        &mut e,
        &format!("operandi.clip.capture items:{a} name:Step"),
    );
    let s = strip_ids(&e, "SH010")[0];
    ok(
        &mut e,
        &format!("operandi.strip.set strip:{s} extrapolation:loop length:30"),
    );
    ok(&mut e, "operandi.shot.enter shot:SH010");
    near(x_at(&e, a, 15), 5.);
    ok(
        &mut e,
        &format!("operandi.strip.set strip:{s} extrapolation:loopOffset"),
    );
    near(x_at(&e, a, 15), 15.);
    near(x_at(&e, a, 25), 25.);
    ok(
        &mut e,
        &format!("operandi.strip.set strip:{s} extrapolation:none length: speed:2"),
    );
    near(x_at(&e, a, 2), 4.);
    near(x_at(&e, a, 5), 10.);
    ok(
        &mut e,
        &format!("operandi.strip.set strip:{s} speed:1 reverse:true"),
    );
    near(x_at(&e, a, 2), 8.);
}

#[test]
fn split_plays_exactly_what_the_strip_played() {
    let (mut e, a) = keyed();
    ok(&mut e, "operandi.shot.add code:SH010 frames:0-10");
    ok(
        &mut e,
        &format!("operandi.clip.capture items:{a} name:Slide"),
    );
    let s = strip_ids(&e, "SH010")[0];
    ok(&mut e, &format!("operandi.strip.set strip:{s} weight:0.9"));
    ok(&mut e, "operandi.shot.enter shot:SH010");
    let before: Vec<f64> = (0..=10).map(|f| x_at(&e, a, f)).collect();
    ok(&mut e, &format!("operandi.strip.split strip:{s} frame:4"));
    assert_eq!(strip_ids(&e, "SH010").len(), 2);
    let after: Vec<f64> = (0..=10).map(|f| x_at(&e, a, f)).collect();
    for (b, c) in before.iter().zip(&after) {
        near(*b, *c);
    }
}

/// A mesh at x = 1, a pass group Material (Oak: x = 2, Walnut: x = 3)
/// used as a Look.
fn looks() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let a = e.scene.active().unwrap().id;
    e.scene.item_mut(a).unwrap().transform.translation = DVec3::new(1., 0., 0.);
    ok(
        &mut e,
        &format!("operandi.passGroup.create name:Material channels:{a}:pos.X"),
    );
    let g = e.scene.current_pass_group().unwrap().id;
    for (name, v) in [("Oak", 2), ("Walnut", 3)] {
        ok(&mut e, &format!("operandi.pass.create name:{name}"));
        ok(
            &mut e,
            &format!("operandi.pass.setValue pass:{name} channel:{a}:pos.X value:{v}"),
        );
    }
    ok(&mut e, "operandi.look.add look:Material");
    (e, a, g)
}

#[test]
fn entering_activates_the_look_the_shot_or_sequence_picks() {
    let (mut e, a, _) = looks();
    ok(&mut e, "operandi.shot.add code:SH010");
    ok(&mut e, "operandi.shot.add code:SH020");
    ok(&mut e, "operandi.sequence.set look:Material option:Oak");
    ok(
        &mut e,
        "operandi.shot.set shot:SH020 look:Material options:Walnut",
    );
    let x = |e: &Editor| e.scene.item(a).unwrap().transform.translation.x;
    ok(&mut e, "operandi.shot.enter shot:SH010");
    near(x(&e), 2.);
    let sh = shot_id(&e, "SH010");
    let take = shot_activate::shot(&e.scene, sh).unwrap().active_take;
    let g = e.scene.shots.looks[0];
    assert!(shot_activate::look_inherited(&e.scene, sh, take, g));
    ok(&mut e, "operandi.shot.enter shot:SH020");
    near(x(&e), 3.);
    // A take overrides its shot.
    ok(&mut e, "operandi.take.add shot:SH020");
    ok(
        &mut e,
        "operandi.take.set shot:SH020 look:Material option:Oak",
    );
    ok(&mut e, "operandi.shot.enter shot:SH020");
    near(x(&e), 2.);
}

#[test]
fn product_matrix_names_and_skips() {
    let (mut e, _, _) = looks();
    ok(&mut e, "operandi.passGroup.create name:Lighting");
    ok(&mut e, "operandi.pass.create name:Studio");
    ok(&mut e, "operandi.pass.create name:Daylight");
    ok(&mut e, "operandi.look.add look:Lighting");
    ok(&mut e, "operandi.shot.add code:PS100 frames:1");
    ok(
        &mut e,
        "operandi.shot.set shot:PS100 look:Material options:Oak,Walnut",
    );
    ok(
        &mut e,
        "operandi.shot.set shot:PS100 look:Lighting options:Studio,Daylight",
    );
    let runs = shot_render::runs(&e.scene, None, true).unwrap();
    let names: Vec<&str> = runs.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(
        names,
        [
            "PS100_Oak_Studio_v1",
            "PS100_Oak_Daylight_v1",
            "PS100_Walnut_Studio_v1",
            "PS100_Walnut_Daylight_v1"
        ]
    );
    ok(
        &mut e,
        "operandi.shot.skip shot:PS100 combo:Walnut,Daylight",
    );
    assert_eq!(shot_render::runs(&e.scene, None, true).unwrap().len(), 3);
    ok(
        &mut e,
        "operandi.shot.template template:{{code}-{lighting}-{material}}",
    );
    let runs = shot_render::runs(&e.scene, None, true).unwrap();
    assert_eq!(runs[0].label, "PS100-Studio-Oak");
    assert_eq!(runs[0].frames.as_deref(), Some(&[1][..]));
    ok(&mut e, "operandi.shot.set shot:PS100 render:false");
    assert!(shot_render::runs(&e.scene, None, true).unwrap().is_empty());
}

#[test]
fn csv_import_matches_codes_and_creates_options() {
    let (mut e, _, g) = looks();
    let text = "code;sequence;name;frames;Material;client;note\n\
                SH010;intro;Chair reveal;1-120;Oak;ACME;Slow push-in\n\
                PS100;stills;Catalogue;1;Oak,Cherry;ACME;\n";
    let report = shot_csv::import(&mut e, text, false, true).unwrap();
    assert!(report.contains("Would add 2"), "{report}");
    assert!(report.contains("Cherry"), "{report}");
    assert!(
        e.scene.shots.sequences.is_empty(),
        "a dry run changes nothing"
    );
    shot_csv::import(&mut e, text, true, false).unwrap();
    assert_eq!(e.scene.shots.sequences.len(), 2);
    let ps = shot_activate::shot(&e.scene, shot_id(&e, "PS100")).unwrap();
    assert_eq!(ps.looks[&g].len(), 2);
    assert_eq!(ps.extra["client"], "ACME");
    assert!(
        e.scene
            .pass_group(g)
            .unwrap()
            .passes
            .iter()
            .any(|p| p.name == "Cherry")
    );
    // A second import updates rows by code instead of adding them.
    shot_csv::import(&mut e, "code,status\nSH010,approved\n", false, false).unwrap();
    let sh = shot_activate::shot(&e.scene, shot_id(&e, "SH010")).unwrap();
    assert_eq!(sh.status, "approved");
    assert_eq!(sh.name, "Chair reveal");
    // Export and import again: the same list.
    let out = shot_csv::export(&e.scene, true);
    let before = e.scene.shots.clone();
    shot_csv::import(&mut e, &out, false, false).unwrap();
    assert_eq!(e.scene.shots, before);
    // One undo step per import; the unchanged round trip records none.
    e.dispatch(Command::Undo).unwrap();
    let sh = shot_activate::shot(&e.scene, shot_id(&e, "SH010")).unwrap();
    assert_eq!(sh.status, "");
}

#[test]
fn shots_save_and_reopen_at_version_180() {
    let (mut e, a) = keyed();
    ok(&mut e, "operandi.shot.add code:SH010");
    ok(&mut e, "operandi.shot.set shot:SH010 note:{Check DOF}");
    ok(
        &mut e,
        &format!("operandi.clip.capture items:{a} name:Slide"),
    );
    ok(&mut e, "operandi.shot.enter shot:SH010");
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"].as_u64(), Some(180));
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.shots, e.scene.shots);
    let mut old = doc.clone();
    old["version"] = 179.into();
    assert!(persistence::decode(&serde_json::to_vec(&old).unwrap()).is_err());
    let plain = Editor::default();
    let v: serde_json::Value =
        serde_json::from_slice(&persistence::encode(&plain.scene).unwrap()).unwrap();
    assert!(v["version"].as_u64().unwrap() < 180);
}

#[test]
fn deleting_the_active_shot_gives_the_animation_back() {
    let (mut e, a) = keyed();
    ok(&mut e, "operandi.shot.add code:SH010");
    ok(
        &mut e,
        &format!("operandi.clip.capture items:{a} name:Slide keep:true"),
    );
    ok(&mut e, "operandi.shot.enter shot:SH010");
    ok(&mut e, "operandi.shot.delete shot:SH010");
    assert!(e.scene.shots.active.is_none());
    near(x_at(&e, a, 5), 5.);
}
