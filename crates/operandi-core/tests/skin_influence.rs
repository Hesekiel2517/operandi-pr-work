//! MUSCLES stage 2, part A (MU-60..66): any item can drive a skin.
use glam::DVec3;
use operandi_core::character_rig::add_locator;
use operandi_core::locator::LocatorKind;
use operandi_core::*;
use serde_json::Value;

fn run(e: &mut Editor, text: &str) -> std::result::Result<Option<String>, String> {
    command_line::run_line(e, text).expect("headless")
}

fn ok(e: &mut Editor, text: &str) -> Option<String> {
    match run(e, text) {
        Ok(answer) => answer,
        Err(err) => panic!("{text}: {err}"),
    }
}

fn err(e: &mut Editor, text: &str) -> String {
    run(e, text).expect_err("should be refused")
}

fn last(e: &Editor) -> u64 {
    e.scene.items.last().unwrap().id
}

/// A bound arm along X from -0.5 to 1 with three joints, and a locator
/// "Bump" just above its middle that isn't in the skin yet.
struct Arm {
    e: Editor,
    mesh: u64,
    joints: [u64; 3],
    bump: u64,
}

const BUMP: DVec3 = DVec3::new(0.25, 0.1, 0.);

fn arm() -> Arm {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let mesh = last(&e);
    e.scene.item_mut(mesh).unwrap().mesh = primitive::segmented_cube(
        DVec3::new(0.25, 0., 0.),
        DVec3::new(1.5, 0.2, 0.2),
        [30, 2, 2],
    )
    .unwrap()
    .into();
    ok(&mut e, "operandi.skel.add position:-0.4,0,0 name:Shoulder");
    let a = last(&e);
    ok(
        &mut e,
        &format!("operandi.skel.add position:0.25,0,0 parent:{a} name:Elbow"),
    );
    let b = last(&e);
    ok(
        &mut e,
        &format!("operandi.skel.add position:0.9,0,0 parent:{b} name:Wrist"),
    );
    let c = last(&e);
    let bump = add_locator(&mut e.scene, LocatorKind::Group, "Bump", None, BUMP).unwrap();
    ok(&mut e, "operandi.anim.setup on:true");
    ok(
        &mut e,
        &format!("operandi.skin.bind items:{mesh} root:{a} type:distance"),
    );
    Arm {
        e,
        mesh,
        joints: [a, b, c],
        bump,
    }
}

/// The arm with Bump added and filled over `radius`, out of Setup mode.
fn bumped(radius: f64) -> Arm {
    let mut a = arm();
    let (mesh, bump) = (a.mesh, a.bump);
    ok(
        &mut a.e,
        &format!("operandi.skin.addInfluence item:{mesh} items:{bump}"),
    );
    ok(
        &mut a.e,
        &format!("operandi.skin.fillByDistance item:{mesh} influences:{bump} radius:{radius}"),
    );
    ok(&mut a.e, "operandi.anim.setup on:false");
    a
}

type Maps = std::collections::BTreeMap<String, std::collections::BTreeMap<u32, f64>>;

fn maps(a: &Arm) -> Maps {
    let mesh = a.e.scene.item(a.mesh).unwrap().mesh.open();
    mesh.attributes.point_weights.clone()
}

fn rest(a: &Arm) -> Vec<DVec3> {
    a.e.scene.item(a.mesh).unwrap().mesh.open().vertices.clone()
}

fn shown(a: &Arm) -> Vec<DVec3> {
    let s = a.e.evaluated(evaluate::Purpose::Final);
    s.item(a.mesh).unwrap().mesh.open().vertices.clone()
}

fn skin(a: &Arm) -> skin::SkinValues {
    skin_commands::skin_op(&a.e.scene, a.mesh).unwrap().1
}

fn totals_are_one(a: &Arm) {
    let m = maps(a);
    for p in 0..rest(a).len() as u32 {
        let t: f64 = m.values().filter_map(|w| w.get(&p)).sum();
        assert!((t - 1.).abs() < 1e-6, "point {p}: {t}");
    }
}

fn move_item(a: &mut Arm, id: u64, by: DVec3) {
    a.e.scene.item_mut(id).unwrap().transform.translation += by;
}

/// The point nearest `at` in the rest mesh.
fn nearest(a: &Arm, at: DVec3) -> usize {
    let r = rest(a);
    (0..r.len())
        .min_by(|x, y| r[*x].distance(at).total_cmp(&r[*y].distance(at)))
        .unwrap()
}

#[test]
fn mu61_add_influence_joins_the_skin_with_an_empty_map_once() {
    let mut a = arm();
    let (mesh, bump) = (a.mesh, a.bump);
    let before = maps(&a);
    let steps = a.e.history.undo.len();
    // The items first, then the bound mesh.
    a.e.scene.select_item(Some(mesh));
    a.e.scene.selection.also = vec![bump].into();
    ok(&mut a.e, "operandi.skin.addInfluence");
    assert_eq!(a.e.history.undo.len(), steps + 1);
    let v = skin(&a);
    assert_eq!(v.joints.last(), Some(&bump));
    assert_eq!(v.maps.last().map(String::as_str), Some("Bump"));
    let after = maps(&a);
    assert!(after["Bump"].is_empty());
    // The other weights are as they were.
    for (name, w) in &before {
        assert_eq!(&after[name], w, "{name}");
    }
    // Again: nothing, and no undo step.
    ok(&mut a.e, "operandi.skin.addInfluence");
    assert_eq!(a.e.history.undo.len(), steps + 1);
    assert_eq!(skin(&a).joints.len(), 4);
    // Undo takes it out again.
    a.e.dispatch(Command::Undo).unwrap();
    assert_eq!(skin(&a).joints.len(), 3);
    assert!(!maps(&a).contains_key("Bump"));
}

#[test]
fn mu61_add_influence_needs_setup_mode_and_a_bound_mesh() {
    let mut a = arm();
    let (mesh, bump) = (a.mesh, a.bump);
    ok(&mut a.e, "operandi.anim.setup on:false");
    let why = err(
        &mut a.e,
        &format!("operandi.skin.addInfluence item:{mesh} items:{bump}"),
    );
    assert!(why.contains("Setup"), "{why}");
    ok(&mut a.e, "operandi.anim.setup on:true");
    let why = err(
        &mut a.e,
        &format!("operandi.skin.addInfluence item:{bump} items:{mesh}"),
    );
    assert!(why.contains("no skin"), "{why}");
    let why = err(
        &mut a.e,
        &format!("operandi.skin.addInfluence item:{mesh} items:{mesh}"),
    );
    assert!(why.contains("own influence"), "{why}");
}

#[test]
fn mu60_an_empty_item_influence_changes_nothing() {
    let mut a = arm();
    let (mesh, bump) = (a.mesh, a.bump);
    ok(&mut a.e, "operandi.anim.setup on:false");
    let before = shown(&a);
    ok(&mut a.e, "operandi.anim.setup on:true");
    ok(
        &mut a.e,
        &format!("operandi.skin.addInfluence item:{mesh} items:{bump}"),
    );
    ok(&mut a.e, "operandi.anim.setup on:false");
    move_item(&mut a, bump, DVec3::new(0., 0.5, 0.));
    assert_eq!(shown(&a), before);
}

#[test]
fn mu62_fill_by_distance_fades_to_the_radius_and_keeps_every_point_at_100() {
    let a = bumped(0.3);
    totals_are_one(&a);
    let m = maps(&a);
    let r = rest(&a);
    let bump = &m["Bump"];
    assert!(!bump.is_empty());
    for (p, at) in r.iter().enumerate() {
        let d = at.distance(BUMP);
        let want = skin_influence::fade(d, 0.3);
        let got = bump.get(&(p as u32)).copied().unwrap_or(0.);
        assert!((got - want).abs() < 1e-9, "point {p}: {got} vs {want}");
        if d < 0.29 {
            assert!(got > 0., "point {p}");
        }
        if d >= 0.3 {
            assert_eq!(got, 0., "point {p}");
        }
    }
    // Full at the item, nothing at the edge, less farther away.
    assert_eq!(skin_influence::fade(0., 0.3), 1.);
    assert_eq!(skin_influence::fade(0.3, 0.3), 0.);
    assert!(skin_influence::fade(0.1, 0.3) > skin_influence::fade(0.2, 0.3));
}

#[test]
fn mu62_filling_again_with_a_smaller_radius_lets_go_of_the_far_points() {
    let mut a = bumped(0.3);
    let (mesh, bump) = (a.mesh, a.bump);
    let wide = maps(&a)["Bump"].len();
    ok(
        &mut a.e,
        &format!("operandi.skin.fillByDistance item:{mesh} influences:{bump} radius:0.15"),
    );
    let narrow = maps(&a)["Bump"].len();
    assert!(narrow < wide, "{narrow} vs {wide}");
    // The points let go still deform by their joints alone (SK-30).
    let far = nearest(&a, DVec3::new(0.25 + 0.25, 0.1, 0.1));
    assert!(!maps(&a)["Bump"].contains_key(&(far as u32)));
    let before = shown(&a)[far];
    move_item(&mut a, bump, DVec3::new(0., 0.2, 0.));
    assert!((shown(&a)[far] - before).length() < 1e-9);
    let why = err(
        &mut a.e,
        &format!("operandi.skin.fillByDistance item:{mesh} influences:{bump} radius:0"),
    );
    assert!(why.contains("Radius"), "{why}");
}

#[test]
fn mu60_points_follow_the_item_by_their_weight() {
    let mut a = bumped(0.3);
    let bump = a.bump;
    let still = shown(&a);
    let by = DVec3::new(0., 0.2, 0.);
    move_item(&mut a, bump, by);
    let moved = shown(&a);
    let w = maps(&a)["Bump"].clone();
    for p in 0..still.len() {
        let want = by * w.get(&(p as u32)).copied().unwrap_or(0.);
        assert!(
            (moved[p] - still[p] - want).length() < 1e-9,
            "point {p}: {:?} vs {want:?}",
            moved[p] - still[p]
        );
    }
    // The joints still do their part: turning the elbow moves the wrist end.
    let tip = nearest(&a, DVec3::new(1., 0., 0.));
    let wrist = a.joints[2];
    move_item(&mut a, wrist, DVec3::new(0., 0.3, 0.));
    assert!((shown(&a)[tip] - moved[tip]).length() > 0.1);
}

#[test]
fn mu63_a_mesh_influence_moves_the_skin_rigidly_not_by_its_shape() {
    let mut a = arm();
    let mesh = a.mesh;
    // A second mesh as the influence; its shape plays no part.
    a.e.scene.new_mesh().unwrap();
    let lump = last(&a.e);
    {
        let item = a.e.scene.item_mut(lump).unwrap();
        item.name = "Lump".into();
        item.mesh = primitive::cube_geometry(DVec3::ZERO, DVec3::splat(0.05))
            .unwrap()
            .into();
        item.transform.translation = BUMP;
    }
    ok(
        &mut a.e,
        &format!("operandi.skin.addInfluence item:{mesh} items:{lump}"),
    );
    ok(
        &mut a.e,
        &format!("operandi.skin.fillByDistance item:{mesh} influences:{lump} radius:0.3"),
    );
    ok(&mut a.e, "operandi.anim.setup on:false");
    let still = shown(&a);
    // Reshaping the lump does nothing to the skin.
    let bigger = primitive::cube_geometry(DVec3::ZERO, DVec3::splat(0.4)).unwrap();
    a.e.scene.item_mut(lump).unwrap().mesh = bigger.into();
    assert_eq!(shown(&a), still);
    // Turning it turns its points about its own place.
    a.e.scene.item_mut(lump).unwrap().transform.rotation.x = 0.4;
    let p = nearest(&a, DVec3::new(0.25, 0.1, 0.1));
    let w = maps(&a)["Lump"][&(p as u32)];
    let turned = BUMP + glam::DQuat::from_rotation_x(0.4) * (rest(&a)[p] - BUMP);
    let want = still[p] + (turned - rest(&a)[p]) * w;
    assert!((shown(&a)[p] - want).length() < 1e-9);
}

/// Mac QA, part A step 7: a muscle's item sits at the world origin while
/// its body is wherever its ends are, so the fill measures from the body.
#[test]
fn mu62_fill_measures_from_a_muscles_line_and_a_meshs_edges() {
    let mut a = arm();
    let mesh = a.mesh;
    // A muscle along the far half of the arm, 5 cm above it; its item
    // stays at the origin, well away from that.
    let s = add_locator(
        &mut a.e.scene,
        LocatorKind::Group,
        "S",
        None,
        DVec3::new(0.5, 0.15, 0.),
    )
    .unwrap();
    let t = add_locator(
        &mut a.e.scene,
        LocatorKind::Group,
        "T",
        None,
        DVec3::new(0.9, 0.15, 0.),
    )
    .unwrap();
    ok(&mut a.e, &format!("operandi.muscle.add start:{s} end:{t}"));
    let muscle = last(&a.e);
    assert_eq!(
        a.e.scene.item(muscle).unwrap().transform.translation,
        DVec3::ZERO
    );
    ok(
        &mut a.e,
        &format!("operandi.skin.addInfluence item:{mesh} items:{muscle}"),
    );
    ok(
        &mut a.e,
        &format!("operandi.skin.fillByDistance item:{mesh} influences:{muscle} radius:0.1"),
    );
    let name = a.e.scene.item(muscle).unwrap().name.clone();
    let weights = maps(&a)[&name].clone();
    assert!(!weights.is_empty(), "the muscle holds some points");
    let r = rest(&a);
    for (p, at) in r.iter().enumerate() {
        // 5 cm from the line on the top face between its ends, out of
        // reach everywhere else.
        let x = at.x.clamp(0.5, 0.9);
        let d = at.distance(DVec3::new(x, 0.15, 0.));
        let w = weights.get(&(p as u32)).copied().unwrap_or(0.);
        assert!((w - skin_influence::fade(d, 0.1)).abs() < 1e-9, "point {p}");
    }
    assert!(weights.keys().all(|p| r[*p as usize].x > 0.4));
    totals_are_one(&a);
    // A mesh whose shape is far from its own origin: measured from its
    // edges, not from the origin.
    a.e.scene.new_mesh().unwrap();
    let bar = last(&a.e);
    {
        let item = a.e.scene.item_mut(bar).unwrap();
        item.name = "Bar".into();
        item.mesh = primitive::cube_geometry(DVec3::new(-0.3, 0.2, 0.), DVec3::splat(0.1))
            .unwrap()
            .into();
    }
    ok(
        &mut a.e,
        &format!("operandi.skin.addInfluence item:{mesh} items:{bar}"),
    );
    ok(
        &mut a.e,
        &format!("operandi.skin.fillByDistance item:{mesh} influences:{bar} radius:0.08"),
    );
    let weights = maps(&a)["Bar"].clone();
    assert!(!weights.is_empty());
    // Only points under the bar (its lower edges are 5 cm above the arm).
    assert!(
        weights
            .keys()
            .all(|p| (r[*p as usize].x + 0.3).abs() < 0.12)
    );
    let under = nearest(&a, DVec3::new(-0.3, 0.1, 0.05));
    assert!(weights.contains_key(&(under as u32)));
    totals_are_one(&a);
}

#[test]
fn mu64_removing_an_influence_gives_its_share_back() {
    let mut a = bumped(0.3);
    let (mesh, bump) = (a.mesh, a.bump);
    let why = err(
        &mut a.e,
        &format!("operandi.skin.removeInfluence item:{mesh} influences:{bump}"),
    );
    assert!(why.contains("Setup"), "{why}");
    ok(&mut a.e, "operandi.anim.setup on:true");
    ok(
        &mut a.e,
        &format!("operandi.skin.removeInfluence item:{mesh} influences:{bump}"),
    );
    assert_eq!(skin(&a).joints, a.joints.to_vec());
    assert!(!maps(&a).contains_key("Bump"));
    totals_are_one(&a);
    // Undo brings it back, weights and all.
    a.e.dispatch(Command::Undo).unwrap();
    assert_eq!(skin(&a).joints.len(), 4);
    assert!(!maps(&a)["Bump"].is_empty());
    totals_are_one(&a);
}

#[test]
fn mu64_deleting_the_item_leaves_the_skin_to_the_others() {
    let mut a = bumped(0.3);
    let bump = a.bump;
    let p = nearest(&a, DVec3::new(0.25, 0.1, 0.1));
    let at_rest = shown(&a)[p];
    move_item(&mut a, bump, DVec3::new(0., 0.2, 0.));
    assert!((shown(&a)[p] - at_rest).length() > 0.05);
    a.e.scene.select_item(Some(bump));
    a.e.dispatch(Command::DeleteItem).unwrap();
    assert!(a.e.scene.item(bump).is_none());
    // The joints carry the point alone, back where they hold it.
    assert!((shown(&a)[p] - at_rest).length() < 1e-9);
    a.e.dispatch(Command::Undo).unwrap();
    assert!((shown(&a)[p] - at_rest).length() > 0.05);
}

#[test]
fn mu60_save_and_reopen_and_old_skins_are_unchanged() {
    let mut a = bumped(0.3);
    let bump = a.bump;
    move_item(&mut a, bump, DVec3::new(0., 0.2, 0.));
    let bytes = persistence::encode(&a.e.scene).unwrap();
    let back = Editor {
        scene: persistence::decode(&bytes).unwrap(),
        ..Default::default()
    };
    assert_eq!(persistence::encode(&back.scene).unwrap(), bytes);
    let reopened = back.evaluated(evaluate::Purpose::Final);
    let reopened = reopened.item(a.mesh).unwrap().mesh.open().vertices.clone();
    assert_eq!(reopened, shown(&a));
    // A joints-only skin reads nothing extra from the scene.
    let plain = arm();
    let item = plain.e.scene.item(plain.mesh).unwrap();
    let op = &item.mesh_stack.as_ref().unwrap().ops[0];
    assert!(op.kind.scene_reads(&plain.e.scene, plain.mesh).is_empty());
}

#[test]
fn mu65_selecting_an_item_influence_finds_its_weight_map() {
    let a = bumped(0.3);
    assert_eq!(
        skin_weights::map_for_joint(&a.e.scene, a.bump),
        Some((a.mesh, "Bump".to_string()))
    );
}

#[test]
fn mu66_the_queries_read_item_influences_and_a_points_weights() {
    let mut a = bumped(0.3);
    let mesh = a.mesh;
    let p = nearest(&a, DVec3::new(0.25, 0.1, 0.1));
    let text = ok(
        &mut a.e,
        &format!("operandi.skin.query item:{mesh} vertex:{p}"),
    )
    .unwrap();
    let q: Value = serde_json::from_str(&text).unwrap();
    let kinds: Vec<&str> = q["joints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|j| j["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["joint", "joint", "joint", "item"]);
    assert_eq!(q["joints"][3]["name"], "Bump");
    let w = q["weights"]["Bump"].as_f64().unwrap();
    assert!((w - maps(&a)["Bump"][&(p as u32)]).abs() < 1e-9);
    let text = ok(
        &mut a.e,
        &format!("operandi.weight.query item:{mesh} vertex:{p}"),
    )
    .unwrap();
    let q: Value = serde_json::from_str(&text).unwrap();
    assert!((q["total"].as_f64().unwrap() - 1.).abs() < 1e-6);
    assert!(q["weights"]["Bump"].as_f64().unwrap() > 0.);
}
