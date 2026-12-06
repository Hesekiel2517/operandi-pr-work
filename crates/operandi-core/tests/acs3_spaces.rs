//! ACS3 port phase 2 step 6 (`acs3_spaces.rs`): a Dynamic controller
//! switches between World, its Default parent and added parents without
//! moving; Animated spaces key each switch; Build Skeleton puts switchers
//! back on Default.
use glam::DVec3;
use operandi_core::character_rig::CharacterRig;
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

fn ctrl(e: &Editor, role: &str) -> u64 {
    rig(e)
        .controller(role)
        .unwrap_or_else(|| panic!("no {role}"))
}

fn at(e: &Editor, id: u64) -> DVec3 {
    rig_commands::evaluated_world(&e.scene, id)
        .w_axis
        .truncate()
}

fn near(a: DVec3, b: DVec3) {
    assert!(a.distance(b) < 1e-6, "{a} vs {b}");
}

fn built() -> Editor {
    let mut e = Editor::default();
    ok(&mut e, "operandi.acs.rigAdd height:2");
    ok(&mut e, "operandi.acs.build");
    ok(&mut e, "operandi.acs.context context:animate");
    e
}

/// The rig's `spaces` from `operandi.acs.query`, by role.
fn space(e: &mut Editor, role: &str) -> Option<Value> {
    let out = command_line::run_line(e, "operandi.acs.query")
        .expect("headless")
        .unwrap()
        .expect("a query answers");
    let v: Value = serde_json::from_str(&out).unwrap();
    v["rigs"][0]["spaces"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["role"] == role)
        .cloned()
}

fn move_root(e: &mut Editor, by: &str) {
    ok(
        e,
        &format!("operandi.acs.controllerMove controller:root.C.main offset:{by}"),
    );
}

#[test]
fn build_makes_the_ik_hands_feet_and_poles_dynamic_on_default() {
    let mut e = built();
    for side in ["L", "R"] {
        for piece in [
            "arm.{}.ikHand",
            "arm.{}.pole",
            "leg.{}.ikHeel",
            "leg.{}.pole",
        ] {
            let role = piece.replace("{}", side);
            let s = space(&mut e, &role).unwrap_or_else(|| panic!("{role} is Fixed"));
            assert_eq!(s["space"], 1, "{role} starts on Default");
            assert_eq!(s["spaceName"], "Default");
            assert_eq!(s["animated"], false);
            assert_eq!(s["spaces"].as_array().unwrap().len(), 2);
        }
    }
    assert!(
        space(&mut e, "arm.L.forearm").is_none(),
        "FK controllers are Fixed"
    );
    // On Default the hand follows the Root controller as before.
    let hand = ctrl(&e, "arm.L.ikHand");
    let before = at(&e, hand);
    move_root(&mut e, "0.5,0,0");
    near(at(&e, hand), before + DVec3::new(0.5, 0., 0.));
}

#[test]
fn switching_to_world_keeps_the_hand_in_place_and_frees_it_from_the_root() {
    let mut e = built();
    let hand = ctrl(&e, "arm.L.ikHand");
    let wrist = rig(&e).joint("arm.L.hand").unwrap();
    let (before, wrist_before) = (at(&e, hand), at(&e, wrist));
    let steps = e.history.undo.len();
    ok(
        &mut e,
        "operandi.acs.spaceSet controller:arm.L.ikHand space:world",
    );
    assert_eq!(e.history.undo.len(), steps + 1, "one undo step");
    near(at(&e, hand), before);
    near(at(&e, wrist), wrist_before);
    assert_eq!(space(&mut e, "arm.L.ikHand").unwrap()["spaceName"], "World");
    // The root moves; the hand stays in the world.
    move_root(&mut e, "0.4,0,0");
    near(at(&e, hand), before);
    // Moving the hand itself works in its new space.
    ok(
        &mut e,
        "operandi.acs.controllerMove controller:arm.L.ikHand offset:0,0.1,0",
    );
    near(at(&e, hand), before + DVec3::new(0., 0.1, 0.));
    // Back to Default: still no jump, and the root carries it again.
    let now = at(&e, hand);
    ok(
        &mut e,
        "operandi.acs.spaceSet controller:arm.L.ikHand space:default",
    );
    near(at(&e, hand), now);
    move_root(&mut e, "-0.4,0,0");
    near(at(&e, hand), now - DVec3::new(0.4, 0., 0.));
}

#[test]
fn an_added_space_is_followed_and_removing_it_goes_back_to_default() {
    let mut e = built();
    let hand = ctrl(&e, "arm.L.ikHand");
    let head = ctrl(&e, "head.C.base");
    let before = at(&e, hand);
    ok(
        &mut e,
        "operandi.acs.spaceAdd controller:arm.L.ikHand parent:head.C.base",
    );
    near(at(&e, hand), before);
    let s = space(&mut e, "arm.L.ikHand").unwrap();
    assert_eq!(s["space"], 2);
    assert_eq!(s["spaces"][2]["item"], head);
    // The head moves: the hand comes with it.
    let head_before = at(&e, head);
    ok(
        &mut e,
        "operandi.acs.controllerMove controller:head.C.base offset:0,0,0.1",
    );
    // (The neck rig bends the move a little; the hand moves as the head.)
    let moved = at(&e, head) - head_before;
    assert!(moved.length() > 0.05);
    near(at(&e, hand), before + moved);
    // Adding the head again only switches to it.
    ok(
        &mut e,
        "operandi.acs.spaceSet controller:arm.L.ikHand space:world",
    );
    ok(
        &mut e,
        "operandi.acs.spaceAdd controller:arm.L.ikHand parent:head.C.base",
    );
    assert_eq!(
        space(&mut e, "arm.L.ikHand").unwrap()["spaces"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    // Remove: back on Default, in place.
    let now = at(&e, hand);
    ok(&mut e, "operandi.acs.spaceRemove controller:arm.L.ikHand");
    near(at(&e, hand), now);
    let s = space(&mut e, "arm.L.ikHand").unwrap();
    assert_eq!(s["space"], 1);
    assert_eq!(s["spaces"].as_array().unwrap().len(), 2);
    // World and Default stay.
    assert!(
        err(&mut e, "operandi.acs.spaceRemove controller:arm.L.ikHand")
            .contains("World and Default")
    );
}

#[test]
fn the_selection_picks_the_controller_and_its_new_space() {
    let mut e = built();
    let pole = ctrl(&e, "leg.L.pole");
    let heel = ctrl(&e, "leg.L.ikHeel");
    e.scene.select_item(Some(pole));
    e.scene.toggle_item(heel);
    ok(&mut e, "operandi.acs.spaceAdd");
    assert_eq!(
        space(&mut e, "leg.L.pole").unwrap()["spaces"][2]["item"],
        heel
    );
}

#[test]
fn an_animated_space_keys_each_switch_and_earlier_frames_keep_theirs() {
    let mut e = built();
    let hand = ctrl(&e, "arm.L.ikHand");
    ok(
        &mut e,
        "operandi.acs.spaceAnimated controller:arm.L.ikHand on:true",
    );
    assert_eq!(space(&mut e, "arm.L.ikHand").unwrap()["animated"], true);
    ok(&mut e, "operandi.time.set frame:24");
    let at_switch = at(&e, hand);
    ok(
        &mut e,
        "operandi.acs.spaceSet controller:arm.L.ikHand space:world",
    );
    near(at(&e, hand), at_switch);
    let piece = space(&mut e, "arm.L.ikHand").unwrap()["switcher"]
        .as_u64()
        .unwrap();
    let curve = &e.scene.animation.channels[&animation::ChannelKey::new(piece, "parent")].curve;
    assert_eq!(curve.keys.len(), 2);
    assert!(curve.stepped);
    assert_eq!(curve.value_at(time_tick::Tick::ZERO), 1.);
    assert_eq!(curve.value_at(time_tick::Tick::from_seconds(1.)), 0.);
    // An added space keyed at 2 s, then removed: its keys go.
    ok(&mut e, "operandi.time.set frame:48");
    ok(
        &mut e,
        "operandi.acs.spaceAdd controller:arm.L.ikHand parent:head.C.base",
    );
    ok(&mut e, "operandi.acs.spaceRemove controller:arm.L.ikHand");
    let curve = &e.scene.animation.channels[&animation::ChannelKey::new(piece, "parent")].curve;
    assert_eq!(curve.keys.len(), 2);
    // Off: the keys go and the switcher is back on Default.
    ok(
        &mut e,
        "operandi.acs.spaceAnimated controller:arm.L.ikHand on:false",
    );
    let s = space(&mut e, "arm.L.ikHand").unwrap();
    assert_eq!(
        (s["animated"].as_bool(), s["space"].as_u64()),
        (Some(false), Some(1))
    );
}

#[test]
fn animation_space_fixed_and_dynamic_and_change_default() {
    let mut e = built();
    let pole = ctrl(&e, "leg.L.pole");
    let before = at(&e, pole);
    ok(
        &mut e,
        "operandi.acs.animSpace controller:leg.L.pole space:fixed",
    );
    assert!(space(&mut e, "leg.L.pole").is_none());
    near(at(&e, pole), before);
    assert!(
        err(
            &mut e,
            "operandi.acs.spaceSet controller:leg.L.pole space:world"
        )
        .contains("Fixed")
    );
    // Any controller can be made Dynamic.
    ok(
        &mut e,
        "operandi.acs.animSpace controller:arm.L.forearm space:dynamic",
    );
    assert_eq!(space(&mut e, "arm.L.forearm").unwrap()["space"], 1);
    // Change Default: the pole follows the reverse foot, without moving.
    ok(
        &mut e,
        "operandi.acs.animSpace controller:leg.L.pole space:dynamic",
    );
    ok(
        &mut e,
        "operandi.acs.spaceDefault controller:leg.L.pole parent:leg.L.ikHeel",
    );
    near(at(&e, pole), before);
    let heel = ctrl(&e, "leg.L.ikHeel");
    assert_eq!(
        space(&mut e, "leg.L.pole").unwrap()["spaces"][1]["item"],
        heel
    );
    ok(
        &mut e,
        "operandi.acs.controllerMove controller:leg.L.ikHeel offset:0.1,0,0",
    );
    near(at(&e, pole), before + DVec3::new(0.1, 0., 0.));
    // The edits are in the Animate context still.
    assert_eq!(rig(&e).context.name(), "animate");
}

#[test]
fn rebuilding_puts_switchers_back_on_default_and_keeps_added_spaces() {
    let mut e = built();
    ok(
        &mut e,
        "operandi.acs.spaceAdd controller:arm.R.ikHand parent:head.C.base",
    );
    ok(
        &mut e,
        "operandi.acs.spaceSet controller:arm.R.pole space:world",
    );
    ok(
        &mut e,
        "operandi.acs.animSpace controller:leg.R.pole space:fixed",
    );
    ok(&mut e, "operandi.acs.context context:guide");
    ok(&mut e, "operandi.acs.build");
    ok(&mut e, "operandi.acs.context context:animate");
    let hand = space(&mut e, "arm.R.ikHand").unwrap();
    assert_eq!(
        (
            hand["space"].as_u64(),
            hand["spaces"].as_array().unwrap().len()
        ),
        (Some(1), 3)
    );
    assert_eq!(space(&mut e, "arm.R.pole").unwrap()["space"], 1);
    assert!(
        space(&mut e, "leg.R.pole").is_none(),
        "a Fixed choice is kept"
    );
    // On Default the hand is where a fresh build puts it.
    let fresh = built();
    near(
        at(&e, ctrl(&e, "arm.R.ikHand")),
        at(&fresh, ctrl(&fresh, "arm.R.ikHand")),
    );
}

#[test]
fn ik_matching_lands_on_the_fk_hand_with_the_hand_on_world() {
    let mut e = built();
    ok(
        &mut e,
        "operandi.acs.spaceSet controller:arm.L.ikHand space:world",
    );
    move_root(&mut e, "0.3,0,0.2");
    ok(&mut e, "operandi.acs.ikfk limb:arm.L to:fk");
    ok(
        &mut e,
        "operandi.acs.controllerTurn controller:arm.L.forearm axis:0,1,0 angle:0.6",
    );
    let wrist = rig(&e).joint("arm.L.hand").unwrap();
    let fk = at(&e, wrist);
    ok(&mut e, "operandi.acs.ikfk limb:arm.L to:ik");
    near(at(&e, wrist), fk);
}

#[test]
fn space_edits_undo_redo_and_save() {
    let mut e = built();
    ok(
        &mut e,
        "operandi.acs.spaceAdd controller:arm.L.ikHand parent:head.C.base",
    );
    ok(
        &mut e,
        "operandi.acs.spaceAnimated controller:arm.L.ikHand on:true",
    );
    let saved = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&saved).unwrap();
    assert_eq!(persistence::encode(&back).unwrap(), saved);
    e.dispatch(Command::Undo).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(
        space(&mut e, "arm.L.ikHand").unwrap()["spaces"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(space(&mut e, "arm.L.ikHand").unwrap()["space"], 2);
}

#[test]
fn space_refusals() {
    let mut e = built();
    e.scene.select_item(None);
    assert!(err(&mut e, "operandi.acs.spaceSet space:world").contains("Select a controller"));
    assert!(
        err(
            &mut e,
            "operandi.acs.spaceSet controller:arm.L.ikHand space:9"
        )
        .contains("spaces 0 (World) to 1")
    );
    assert!(
        err(
            &mut e,
            "operandi.acs.spaceSet controller:arm.L.ikHand space:Cup"
        )
        .contains("No space Cup")
    );
    assert!(
        err(
            &mut e,
            "operandi.acs.spaceAdd controller:arm.L.ikHand parent:Nothing"
        )
        .contains("No item named")
    );
    assert!(
        err(
            &mut e,
            "operandi.acs.spaceAdd controller:arm.L.ikHand parent:arm.L.ikHand"
        )
        .contains("own space")
    );
    assert!(
        err(
            &mut e,
            "operandi.acs.animSpace controller:arm.L.ikHand space:wobbly"
        )
        .contains("fixed, dynamic")
    );
    // A loop: the hand can't follow something that follows the hand.
    ok(
        &mut e,
        "operandi.acs.animSpace controller:root.C.main space:dynamic",
    );
    assert!(
        !err(
            &mut e,
            "operandi.acs.spaceAdd controller:root.C.main parent:arm.L.ikHand"
        )
        .is_empty()
    );
}

#[test]
fn making_a_switched_space_fixed_keeps_the_controller_in_place() {
    let mut e = built();
    let hand = ctrl(&e, "arm.L.ikHand");
    ok(
        &mut e,
        "operandi.acs.spaceSet controller:arm.L.ikHand space:world",
    );
    move_root(&mut e, "0.3,0,0");
    let before = at(&e, hand);
    ok(
        &mut e,
        "operandi.acs.animSpace controller:arm.L.ikHand space:fixed",
    );
    near(at(&e, hand), before);
    // Fixed: the Root carries it again.
    move_root(&mut e, "0.1,0,0");
    near(at(&e, hand), before + DVec3::new(0.1, 0., 0.));
}

#[test]
fn switching_space_settles_a_dragged_tool() {
    // UIC-307: the Space field is lit with a tool on. The switch settles
    // the drag as its own step, runs as the next, and the tool starts
    // again.
    let mut e = built();
    e.dispatch(Command::NewMesh).unwrap();
    let mesh = e.scene.selection.item.unwrap();
    e.dispatch(Command::Mode(Mode::Item)).unwrap();
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let start = e.history.undo.len();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = DVec3::X;
    e.dispatch(Command::Preview(p)).unwrap();
    let moved = e.scene.item(mesh).unwrap().transform.clone();
    ok(
        &mut e,
        "operandi.acs.spaceSet controller:arm.L.ikHand space:world",
    );
    assert_eq!(space(&mut e, "arm.L.ikHand").unwrap()["spaceName"], "World");
    let live = e.session.live.as_ref().expect("Move starts again");
    assert_eq!(live.tool, Tool::Move);
    assert_eq!(live.params.delta, DVec3::ZERO);
    assert_eq!(e.history.undo.len(), start + 2);
    assert_eq!(e.scene.item(mesh).unwrap().transform, moved);
    // Undo takes back the switch only, then the move.
    e.dispatch(Command::Drop).unwrap();
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(
        space(&mut e, "arm.L.ikHand").unwrap()["spaceName"],
        "Default"
    );
    assert_eq!(e.scene.item(mesh).unwrap().transform, moved);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(mesh).unwrap().transform != moved);
}
