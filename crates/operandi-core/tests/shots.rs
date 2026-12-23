//! The shot list (shots/): one row per shot on top of render passes. A
//! shot picks passes, a camera and frames and never stores scene changes;
//! renders are named from a template, several picked passes render once
//! per combination, CSV goes both ways with `|` inside cells, and the
//! list survives undo and save/reopen at native version 183.
use glam::DVec3;
use operandi_core::shots::{shot_csv, shot_render};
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
fn shot_id(e: &Editor, code: &str) -> u64 {
    operandi_core::shots::shot_args::find_shot(&e.scene, code).unwrap()
}
fn codes(e: &Editor) -> Vec<String> {
    e.scene.shots.shots.iter().map(|s| s.code.clone()).collect()
}

/// A mesh at x = 1 and a pass group Material (Oak: x = 2, Walnut: x = 3)
/// shown as a shot list column.
fn materials() -> (Editor, u64, u64) {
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
    ok(&mut e, "operandi.shot.showGroup group:Material");
    (e, a, g)
}

fn x(e: &Editor, a: u64) -> f64 {
    e.scene.item(a).unwrap().transform.translation.x
}

#[test]
fn shots_get_codes_rows_and_one_undo_step_each() {
    let mut e = Editor::default();
    ok(&mut e, "operandi.shot.add name:{Chair reveal} frames:1-120");
    ok(&mut e, "operandi.shot.add");
    assert_eq!(codes(&e), ["SH010", "SH020"]);
    let first = &e.scene.shots.shots[0];
    assert_eq!(
        (first.name.as_str(), first.frames),
        ("Chair reveal", Some((1, 120)))
    );
    assert!(fails(&mut e, "operandi.shot.add code:SH010").contains("already"));
    assert!(fails(&mut e, "operandi.shot.set shot:SH010 frames:9-3").contains("before"));
    ok(&mut e, "operandi.shot.duplicate shot:SH010");
    assert_eq!(codes(&e), ["SH010", "SH010 (2)", "SH020"]);
    ok(&mut e, "operandi.shot.move shot:SH020 index:0");
    assert_eq!(codes(&e), ["SH020", "SH010", "SH010 (2)"]);
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(codes(&e), ["SH010", "SH020"]);
    ok(&mut e, "operandi.shot.delete shot:SH020");
    assert_eq!(codes(&e), ["SH010"]);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(codes(&e), ["SH010", "SH020"]);
}

#[test]
fn entering_picks_passes_camera_and_frames_and_leaving_restores() {
    let (mut e, a, _) = materials();
    e.dispatch(Command::NewCamera).unwrap();
    let cam = e.scene.active().unwrap().id;
    let before_cam = e.scene.render_camera();
    let (start, end) = (e.scene.time.start, e.scene.time.end);
    ok(
        &mut e,
        &format!("operandi.shot.add code:SH010 frames:10-20 camera:{cam}"),
    );
    ok(
        &mut e,
        "operandi.shot.set shot:SH010 group:Material passes:Walnut",
    );
    ok(&mut e, "operandi.shot.add code:SH020");
    ok(
        &mut e,
        "operandi.shot.set shot:SH020 group:Material passes:Oak",
    );
    ok(&mut e, "operandi.shot.enter shot:SH010");
    near(x(&e, a), 3.);
    assert_eq!(e.scene.render_camera(), Some(cam));
    assert_eq!(e.scene.time.start, e.scene.time.rate.tick_of(10));
    // Switching shot to shot keeps the range from before the first.
    ok(&mut e, "operandi.shot.enter shot:SH020");
    near(x(&e, a), 2.);
    ok(&mut e, "operandi.shot.leave");
    assert!(e.scene.shots.active.is_none());
    assert_eq!((e.scene.time.start, e.scene.time.end), (start, end));
    assert_eq!(e.scene.render_camera(), before_cam);
    // One undo step takes the leave back.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(
        e.scene.shots.active.as_ref().map(|x| x.shot),
        Some(shot_id(&e, "SH020"))
    );
}

#[test]
fn a_shot_only_picks_so_pass_edits_reach_every_shot() {
    let (mut e, a, g) = materials();
    ok(&mut e, "operandi.shot.add code:SH010");
    ok(
        &mut e,
        "operandi.shot.set shot:SH010 group:Material passes:Walnut",
    );
    ok(&mut e, "operandi.shot.add code:SH020");
    ok(
        &mut e,
        "operandi.shot.set shot:SH020 group:Material passes:Walnut",
    );
    ok(&mut e, "operandi.shot.enter shot:SH010");
    let before = e.scene.shots.shots.clone();
    ok(
        &mut e,
        &format!("operandi.pass.setValue pass:Walnut channel:{a}:pos.X value:7"),
    );
    assert_eq!(e.scene.shots.shots, before, "the shot stored nothing");
    ok(&mut e, "operandi.shot.enter shot:SH020");
    near(x(&e, a), 7.);
    // A deleted pass drops out of the picks.
    let walnut = e
        .scene
        .pass_group(g)
        .unwrap()
        .passes
        .iter()
        .find(|p| p.name == "Walnut")
        .unwrap()
        .id;
    ok(&mut e, &format!("operandi.pass.delete pass:{walnut}"));
    assert!(e.scene.shots.shots.iter().all(|s| s.passes.is_empty()));
}

#[test]
fn several_passes_render_once_per_combination_with_template_names() {
    let (mut e, _, _) = materials();
    ok(&mut e, "operandi.passGroup.create name:Lighting");
    ok(&mut e, "operandi.pass.create name:Studio");
    ok(&mut e, "operandi.pass.create name:Daylight");
    ok(&mut e, "operandi.shot.showGroup group:Lighting");
    ok(&mut e, "operandi.shot.add code:PS100 frames:1");
    ok(
        &mut e,
        "operandi.shot.set shot:PS100 group:Material passes:{Oak|Walnut}",
    );
    ok(
        &mut e,
        "operandi.shot.set shot:PS100 group:Lighting passes:{Studio|Daylight}",
    );
    let runs = shot_render::runs(&e.scene, None, true).unwrap();
    let names: Vec<&str> = runs.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(
        names,
        [
            "PS100_Oak_Studio",
            "PS100_Oak_Daylight",
            "PS100_Walnut_Studio",
            "PS100_Walnut_Daylight"
        ]
    );
    ok(
        &mut e,
        "operandi.shot.skip shot:PS100 combo:{Walnut|Daylight}",
    );
    assert_eq!(shot_render::runs(&e.scene, None, true).unwrap().len(), 3);
    ok(
        &mut e,
        "operandi.shot.set shot:PS100 column:client value:ACME",
    );
    ok(
        &mut e,
        "operandi.shot.template template:{{client}-{code}-{lighting}-{material}-v001}",
    );
    let runs = shot_render::runs(&e.scene, None, true).unwrap();
    assert_eq!(runs[0].label, "ACME-PS100-Studio-Oak-v001");
    assert_eq!(runs[0].frames.as_deref(), Some(&[1][..]));
    // A template that names two renders alike is refused.
    ok(&mut e, "operandi.shot.template template:{{code}}");
    assert!(
        shot_render::runs(&e.scene, None, true)
            .unwrap_err()
            .contains("Two renders")
    );
    ok(&mut e, "operandi.shot.set shot:PS100 render:false");
    assert!(shot_render::runs(&e.scene, None, true).unwrap().is_empty());
    assert!(fails(&mut e, "operandi.shot.render").contains("Nothing to render"));
}

#[test]
fn csv_lists_use_a_bar_so_comma_rows_split_right() {
    let (mut e, _, g) = materials();
    let text = "code,name,frames,Material,client,note\n\
                SH010,Chair reveal,1-120,Oak,ACME,\"Slow push-in, low\"\n\
                PS100,Catalogue,1,Oak|Cherry,ACME,\n";
    let report = shot_csv::import(&mut e, text, false, true).unwrap();
    assert!(report.contains("Would add 2"), "{report}");
    assert!(report.contains("Cherry"), "{report}");
    assert!(e.scene.shots.shots.is_empty(), "a dry run changes nothing");
    shot_csv::import(&mut e, text, true, false).unwrap();
    let ps = e.scene.shots.shot(shot_id(&e, "PS100")).unwrap();
    assert_eq!(ps.passes[&g].len(), 2);
    assert_eq!(ps.extra["client"], "ACME");
    let sh = e.scene.shots.shot(shot_id(&e, "SH010")).unwrap();
    assert_eq!(sh.note, "Slow push-in, low");
    // A second import updates rows by code instead of adding them.
    shot_csv::import(&mut e, "code;status\nSH010;approved\n", false, false).unwrap();
    assert_eq!(codes(&e), ["SH010", "PS100"]);
    let sh = e.scene.shots.shot(shot_id(&e, "SH010")).unwrap();
    assert_eq!(
        (sh.status.as_str(), sh.name.as_str()),
        ("approved", "Chair reveal")
    );
    // Export and import again, both separators: the same list.
    for semicolon in [false, true] {
        let out = shot_csv::export(&e.scene, semicolon);
        assert!(out.contains("Oak|Cherry"), "{out}");
        let before = e.scene.shots.clone();
        shot_csv::import(&mut e, &out, false, false).unwrap();
        assert_eq!(e.scene.shots, before);
    }
    // One undo step per import; the unchanged round trips record none.
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.shots.shot(shot_id(&e, "SH010")).unwrap().status, "");
}

#[test]
fn csv_group_columns_can_make_a_pass_group() {
    let mut e = Editor::default();
    let text = "code,group:Lighting\nSH010,Studio|Night\n";
    assert!(
        shot_csv::import(&mut e, text, false, false)
            .unwrap()
            .contains("not found")
    );
    let mut e = Editor::default();
    shot_csv::import(&mut e, text, true, false).unwrap();
    let g = e
        .scene
        .render_passes
        .groups
        .iter()
        .find(|g| g.name == "Lighting")
        .unwrap();
    assert_eq!(g.passes.len(), 2);
    assert_eq!(e.scene.shots.groups, [g.id]);
}

#[test]
fn shots_save_and_reopen_at_version_183() {
    let (mut e, _, _) = materials();
    ok(&mut e, "operandi.shot.add code:SH010 note:{Check DOF}");
    ok(
        &mut e,
        "operandi.shot.set shot:SH010 group:Material passes:Oak",
    );
    ok(&mut e, "operandi.shot.enter shot:SH010");
    let bytes = persistence::encode(&e.scene).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"].as_u64(), Some(183));
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.shots, e.scene.shots);
    let mut old = doc.clone();
    old["version"] = 181.into();
    assert!(persistence::decode(&serde_json::to_vec(&old).unwrap()).is_err());
    let plain = Editor::default();
    let v: serde_json::Value =
        serde_json::from_slice(&persistence::encode(&plain.scene).unwrap()).unwrap();
    assert!(v["version"].as_u64().unwrap() < 182);
}

#[test]
fn deleting_the_entered_shot_leaves_it_first() {
    let mut e = Editor::default();
    let (start, end) = (e.scene.time.start, e.scene.time.end);
    ok(&mut e, "operandi.shot.add code:SH010 frames:5-6");
    ok(&mut e, "operandi.shot.enter shot:SH010");
    ok(&mut e, "operandi.shot.delete shot:SH010");
    assert!(e.scene.shots.active.is_none());
    assert_eq!((e.scene.time.start, e.scene.time.end), (start, end));
}
