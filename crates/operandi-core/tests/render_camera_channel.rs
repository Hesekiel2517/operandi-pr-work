//! The render camera as a channel of the Render item
//! (render_camera_channel.rs): switched, keyed, held by passes and actions,
//! and over all of them the entered shot's camera.
use operandi_core::animation::ChannelKey;
use operandi_core::*;

const CHANNEL: &str = "layer:0:renderCamera";

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("a headless command line")
}
#[track_caller]
fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = line(e, text) {
        panic!("{text}: {err}");
    }
}
/// A scene with three cameras; the first renders.
fn cameras() -> (Editor, [u64; 3]) {
    let mut e = Editor::default();
    let ids = [(); 3].map(|()| {
        let s = &mut e.scene;
        s.add_camera(Default::default(), Default::default())
            .unwrap()
    });
    e.scene.set_render_camera(ids[0]).unwrap();
    (e, ids)
}
fn pick(e: &mut Editor, id: u64) {
    e.dispatch(Command::SetRenderCamera(id)).unwrap();
}
fn go(e: &mut Editor, frame: i64) {
    ok(e, &format!("operandi.time.set frame:{frame}"));
}
fn key(e: &mut Editor, frame: i64, id: u64) {
    ok(
        e,
        &format!("operandi.key.add channel:{CHANNEL} frame:{frame} value:{id}"),
    );
}
#[track_caller]
fn at(e: &mut Editor, frame: i64, want: u64) {
    go(e, frame);
    assert_eq!(e.scene.render_camera(), Some(want), "at frame {frame}");
}
fn reopen(e: &Editor) -> Editor {
    Editor {
        scene: persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap(),
        ..Default::default()
    }
}
fn version(s: &Scene) -> u64 {
    let bytes = persistence::encode(s).unwrap();
    let doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    doc["version"].as_u64().unwrap()
}
/// A pass group carrying the camera: Close stores `close`, Plain nothing.
fn passes(e: &mut Editor, close: u64) {
    ok(
        e,
        &format!("operandi.passGroup.create name:Views channels:{CHANNEL}"),
    );
    ok(e, "operandi.pass.create name:Close");
    ok(e, "operandi.pass.create name:Plain");
    ok(
        e,
        &format!("operandi.pass.setValue pass:Close channel:{CHANNEL} value:{close}"),
    );
}
fn stored(e: &Editor, pass: usize) -> Option<String> {
    let a = render_passes::ChannelAddr::parse(CHANNEL).unwrap();
    let g = e.scene.current_pass_group().unwrap();
    g.passes[pass].values.get(&a).cloned()
}

#[test]
fn it_reads_and_sets_like_any_channel() {
    let (mut e, [a, b, _]) = cameras();
    ok(&mut e, &format!("item.channel renderCamera {b} layer:0"));
    assert_eq!(e.scene.render_camera(), Some(b));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.render_camera(), Some(a));
    assert!(line(&mut e, "item.channel renderCamera 99999 layer:0").is_err());
    assert_eq!(e.scene.render_camera(), Some(a));
}

#[test]
fn keys_cut_between_cameras_and_survive_reopening() {
    let (mut e, [a, b, c]) = cameras();
    key(&mut e, 0, a);
    key(&mut e, 10, c);
    key(&mut e, 20, b);
    let mut back = reopen(&e);
    assert_eq!(back.scene, e.scene);
    for e in [&mut e, &mut back] {
        at(e, 0, a);
        // Never a camera in between: a key is a cut.
        at(e, 9, a);
        at(e, 10, c);
        at(e, 19, c);
        at(e, 20, b);
        at(e, 50, b);
    }
    // Render ranges read other times from a posed copy.
    let t = e.scene.time.rate.tick_of(12);
    let posed = animation::evaluate_at(&e.scene, t);
    assert_eq!(posed.render_camera(), Some(c));
}

#[test]
fn a_switch_keys_itself_once_the_channel_has_keys() {
    let (mut e, [a, b, _]) = cameras();
    key(&mut e, 0, a);
    go(&mut e, 12);
    pick(&mut e, b);
    at(&mut e, 11, a);
    at(&mut e, 12, b);
    go(&mut e, 12);
    e.dispatch(Command::Undo).unwrap();
    at(&mut e, 12, a);
}

#[test]
fn a_pass_stores_the_camera_and_gives_it_back() {
    let (mut e, [a, b, c]) = cameras();
    passes(&mut e, b);
    ok(&mut e, "operandi.pass.activate pass:Close");
    assert_eq!(e.scene.render_camera(), Some(b));
    // A switch inside the pass belongs to the pass.
    pick(&mut e, c);
    assert_eq!(stored(&e, 0), Some(c.to_string()));
    ok(&mut e, "operandi.pass.activate pass:Plain");
    assert_eq!(e.scene.render_camera(), Some(a));
    let mut back = reopen(&e);
    ok(&mut back, "operandi.pass.activate pass:Close");
    assert_eq!(back.scene.render_camera(), Some(c));
}

#[test]
fn a_pass_wins_over_the_keys() {
    let (mut e, [a, b, c]) = cameras();
    key(&mut e, 0, a);
    key(&mut e, 10, c);
    passes(&mut e, b);
    go(&mut e, 0);
    ok(&mut e, "operandi.pass.activate pass:Close");
    at(&mut e, 0, b);
    at(&mut e, 10, b);
    let keys = e.scene.animation.channels.clone();
    // A pass that stores no camera plays the keys, also after an edit.
    ok(&mut e, "operandi.pass.activate pass:Plain");
    at(&mut e, 10, c);
    at(&mut e, 0, a);
    go(&mut e, 10);
    e.dispatch(Command::NewMesh).unwrap();
    assert_eq!(stored(&e, 1), None);
    // A switch in a pass goes into the pass, never into the keys.
    ok(&mut e, "operandi.pass.activate pass:Close");
    pick(&mut e, a);
    assert_eq!(stored(&e, 0), Some(a.to_string()));
    assert_eq!(e.scene.animation.channels, keys);
    go(&mut e, 0);
    ok(&mut e, "operandi.pass.activate pass:none");
    at(&mut e, 0, a);
    at(&mut e, 10, c);
}

#[test]
fn deactivating_at_another_time_shows_the_keys_there() {
    let (mut e, [a, b, c]) = cameras();
    key(&mut e, 0, a);
    key(&mut e, 10, c);
    passes(&mut e, b);
    go(&mut e, 0);
    ok(&mut e, "operandi.pass.activate pass:Close");
    go(&mut e, 10);
    ok(&mut e, "operandi.pass.activate pass:none");
    assert_eq!(e.scene.render_camera(), Some(c));
}

#[test]
fn each_action_has_its_own_camera() {
    let (mut e, [a, b, c]) = cameras();
    let k = ChannelKey::parse(CHANNEL).unwrap();
    let actor = e.new_actor("Edit", &[], &[k]).unwrap();
    let wide = e.new_action("Wide", false).unwrap();
    pick(&mut e, b);
    let cut = e.new_action("Cut", false).unwrap();
    key(&mut e, 0, c);
    key(&mut e, 10, b);
    e.activate_action(actor, Some(wide)).unwrap();
    at(&mut e, 0, b);
    at(&mut e, 10, b);
    let mut back = reopen(&e);
    for e in [&mut e, &mut back] {
        e.activate_action(actor, Some(cut)).unwrap();
        at(e, 0, c);
        at(e, 10, b);
        // Linear playback of an action still cuts.
        e.set_action_interpolation(cut, anim_curve::PlayAs::Linear)
            .unwrap();
        at(e, 5, c);
        e.activate_action(actor, None).unwrap();
        assert_eq!(e.scene.render_camera(), Some(a));
    }
}

#[test]
fn an_action_layer_changes_the_camera_over_its_action() {
    for kind in ["override", "additive"] {
        let (mut e, [_, b, c]) = cameras();
        let k = ChannelKey::parse(CHANNEL).unwrap();
        e.new_actor("Edit", &[], &[k]).unwrap();
        e.new_action("Cut", false).unwrap();
        key(&mut e, 0, b);
        ok(&mut e, &format!("operandi.actionLayer.new type:{kind}"));
        go(&mut e, 0);
        pick(&mut e, c);
        at(&mut e, 5, c);
        let mut back = reopen(&e);
        at(&mut back, 5, c);
        let layer = e.scene.layer_or_active(None).unwrap().2.id;
        e.mute_layer(layer, true).unwrap();
        at(&mut e, 5, b);
    }
}

#[test]
fn a_shots_camera_wins_and_changes_nothing_else() {
    let (mut e, [a, b, c]) = cameras();
    key(&mut e, 0, a);
    key(&mut e, 10, c);
    passes(&mut e, a);
    ok(&mut e, "operandi.shot.showGroup group:Views");
    ok(
        &mut e,
        &format!("operandi.shot.add code:SH010 frames:0-20 camera:{b}"),
    );
    ok(
        &mut e,
        "operandi.shot.set shot:SH010 group:Views passes:Close",
    );
    go(&mut e, 0);
    let keys = e.scene.animation.channels.clone();
    ok(&mut e, "operandi.shot.enter shot:SH010");
    let mut back = reopen(&e);
    assert_eq!(back.scene, e.scene);
    for e in [&mut e, &mut back] {
        at(e, 0, b);
        at(e, 10, b);
        // Switching passes, or cameras, inside the shot.
        ok(e, "operandi.pass.activate pass:Plain");
        at(e, 10, b);
        pick(e, c);
        at(e, 0, c);
        e.dispatch(Command::NewMesh).unwrap();
        assert_eq!(stored(e, 0), Some(a.to_string()), "the pass is untouched");
        assert_eq!(stored(e, 1), None);
        assert_eq!(e.scene.animation.channels, keys);
        ok(e, "operandi.shot.leave");
        at(e, 0, a);
        at(e, 10, c);
    }
}

#[test]
fn a_file_saved_inside_a_shot_before_this_still_leaves_well() {
    let (mut e, [a, b, _]) = cameras();
    ok(&mut e, &format!("operandi.shot.add code:SH010 camera:{b}"));
    ok(&mut e, "operandi.shot.enter shot:SH010");
    // As older versions saved it: the shot's camera in the scene, the one
    // before it beside the range.
    let shot = e.scene.shots.active.as_mut().unwrap();
    shot.camera = None;
    shot.before.as_mut().unwrap().camera = Some(a);
    e.scene.render_camera = Some(b);
    let mut old = reopen(&e);
    assert_eq!(old.scene.render_camera(), Some(b));
    ok(&mut old, "operandi.shot.leave");
    assert_eq!(old.scene.render_camera(), Some(a));
}

#[test]
fn a_deleted_camera_falls_back_to_the_first() {
    let (mut e, [a, _, c]) = cameras();
    key(&mut e, 0, a);
    key(&mut e, 10, c);
    e.scene.select_item(Some(c));
    e.dispatch(Command::DeleteItem).unwrap();
    at(&mut e, 10, a);
    assert!(animation::pending(&e.scene).is_empty());
}

#[test]
fn only_scenes_that_use_it_need_the_new_version() {
    let (mut e, [a, _, _]) = cameras();
    let ours = u64::from(scene_features::version_of("render_camera_channel").unwrap());
    assert!(version(&e.scene) < ours);
    key(&mut e, 0, a);
    assert!(version(&e.scene) >= ours);
}

/// Rec with a render setting and the camera changed at once: each joins
/// once, and a camera its own keys moved doesn't join.
#[test]
fn rec_takes_the_camera_once_and_leaves_a_keyed_cut() {
    let recorded = |keyed: bool| {
        let (mut e, ids) = cameras();
        ok(
            &mut e,
            "operandi.passGroup.create name:Looks channels:layer:0:denoise",
        );
        if keyed {
            key(&mut e, 0, ids[0]);
            key(&mut e, 10, ids[1]);
            go(&mut e, 0);
        }
        let before = e.scene.clone();
        if keyed {
            go(&mut e, 10);
        } else {
            pick(&mut e, ids[1]);
        }
        assert_eq!(e.scene.render_camera(), Some(ids[1]));
        e.scene.render.samples += 1;
        let group = e.scene.render_passes.groups[0].id;
        render_passes::record_changes(&before, &mut e.scene, group);
        let joined = &e.scene.render_passes.groups[0].channels;
        let count = |name: &str| joined.iter().filter(|a| a.name == name).count();
        (count("renderCamera"), count("samples"))
    };
    assert_eq!(recorded(false), (1, 1));
    assert_eq!(recorded(true), (0, 1));
}
