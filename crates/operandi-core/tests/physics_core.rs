//! Physics, core side (physics handoff spec, stages 0 and 1): bodies and
//! the Dynamics Solver as scene data, the commands, the scene adapter,
//! live play and scrubbing, stale frames, Bake to Keys and the `.opsim`
//! cache file. Names are Operandi's own provisional ones (PHYS-Q01).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::physics_items::{BodyRole, ColliderChoice};
use operandi_core::physics_runtime::FrameStatus;
use operandi_core::*;
use serde_json::Value;

fn ok(e: &mut Editor, text: &str) -> Option<String> {
    match command_line::run_line(e, text).expect("headless") {
        Ok(answer) => answer,
        Err(err) => panic!("{text}: {err}"),
    }
}

fn err(e: &mut Editor, text: &str) -> String {
    command_line::run_line(e, text)
        .expect("headless")
        .expect_err("should be refused")
}

/// A box mesh item `size` across, centred at `at`; it is selected.
fn add_box(e: &mut Editor, name: &str, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

/// A ground slab whose top is at y = 0, and a 1 m box dropped from 3 m
/// above it: the box is dynamic, the slab a collider.
struct Drop {
    e: Editor,
    ground: u64,
    body: u64,
}

fn drop_scene() -> Drop {
    let mut e = Editor::default();
    let ground = add_box(&mut e, "Ground", dvec3(0., -0.5, 0.), dvec3(20., 1., 20.));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{ground}"),
    );
    let body = add_box(&mut e, "Box", dvec3(0., 3., 0.), DVec3::ONE);
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{body}"));
    Drop { e, ground, body }
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

fn height(e: &Editor, id: u64) -> f64 {
    e.scene.world_matrix(id).unwrap().w_axis.y
}

fn solver(e: &Editor) -> u64 {
    e.scene.dynamics_solvers().next().expect("a solver").id
}

/// The cache status of `frame` in the first solver's cache bar.
fn status(e: &Editor, frame: i64) -> FrameStatus {
    let bar = e
        .physics_cache_bars()
        .into_iter()
        .next()
        .expect("a cache bar");
    bar.frames[usize::try_from(frame - bar.start).unwrap()]
}

/// Make Dynamic adds the role and, in a scene without one, a Dynamics
/// Solver; both go away with one undo.
#[test]
fn make_dynamic_adds_a_solver_in_one_undo_step() {
    let mut e = Editor::default();
    let id = add_box(&mut e, "Box", DVec3::ZERO, DVec3::ONE);
    ok(&mut e, "operandi.physics.makeDynamic");
    let body = e.scene.item(id).unwrap().physics_body().unwrap();
    assert_eq!(body.role, BodyRole::Dynamic);
    assert_eq!(e.scene.dynamics_solvers().count(), 1);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.item(id).unwrap().physics_body().is_none());
    assert_eq!(e.scene.dynamics_solvers().count(), 0);
    e.dispatch(Command::Redo).unwrap();
    assert!(e.scene.item(id).unwrap().physics_body().is_some());
    assert_eq!(e.scene.dynamics_solvers().count(), 1);
}

/// Nothing picked, a solver picked or an unknown item: refused, and the
/// scene is unchanged.
#[test]
fn make_refuses_what_cannot_be_a_body() {
    let mut e = Editor::default();
    e.scene.select_item(None);
    assert!(!err(&mut e, "operandi.physics.makeDynamic").is_empty());
    ok(&mut e, "operandi.physics.solver.add");
    let s = solver(&e);
    let before = e.scene.clone();
    assert!(!err(&mut e, &format!("operandi.physics.makeDynamic item:{s}")).is_empty());
    assert!(!err(&mut e, "operandi.physics.makeDynamic item:999999").is_empty());
    assert_eq!(e.scene.items.len(), before.items.len());
    assert!(e.scene.item(s).unwrap().physics_body().is_none());
}

/// Body settings: each edit is checked, applies to the body, and undoes.
#[test]
fn body_settings_edit_check_and_undo() {
    let Drop { mut e, body, .. } = drop_scene();
    ok(
        &mut e,
        &format!("operandi.physics.set item:{body} attr:shape value:sphere"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.set item:{body} attr:density value:250"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.set item:{body} attr:velocity value:{{1,2,3}}"),
    );
    let b = e.scene.item(body).unwrap().physics_body().unwrap().clone();
    assert_eq!(b.shape, ColliderChoice::Sphere);
    assert_eq!(b.density, 250.0);
    assert_eq!(b.velocity, dvec3(1., 2., 3.));
    assert!(
        !err(
            &mut e,
            &format!("operandi.physics.set item:{body} attr:density value:-1")
        )
        .is_empty()
    );
    assert!(
        !err(
            &mut e,
            &format!("operandi.physics.set item:{body} attr:nonsense value:1")
        )
        .is_empty()
    );
    e.dispatch(Command::Undo).unwrap();
    let b = e.scene.item(body).unwrap().physics_body().unwrap();
    assert_eq!(b.velocity, DVec3::ZERO);
    assert_eq!(b.density, 250.0);
}

/// Solver settings: edits apply and undo; bad values are refused.
#[test]
fn solver_settings_edit_and_undo() {
    let Drop { mut e, .. } = drop_scene();
    ok(&mut e, "operandi.physics.solver.set attr:substeps value:8");
    ok(&mut e, "operandi.physics.solver.set attr:end value:48");
    let s = e
        .scene
        .item(solver(&e))
        .unwrap()
        .dynamics_solver()
        .unwrap()
        .clone();
    assert_eq!(s.substeps, 8);
    assert_eq!(s.end, Some(48));
    assert!(!err(&mut e, "operandi.physics.solver.set attr:substeps value:0").is_empty());
    e.dispatch(Command::Undo).unwrap();
    let s = e.scene.item(solver(&e)).unwrap().dynamics_solver().unwrap();
    assert_eq!(s.end, None);
}

/// Bodies and the solver survive save and reopen.
#[test]
fn bodies_and_solver_save_and_reopen() {
    let Drop {
        mut e,
        ground,
        body,
    } = drop_scene();
    ok(
        &mut e,
        &format!("operandi.physics.set item:{body} attr:bounce value:0.25"),
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&bytes).unwrap();
    for id in [ground, body] {
        assert_eq!(
            back.item(id).unwrap().physics_body(),
            e.scene.item(id).unwrap().physics_body()
        );
    }
    let s = solver(&e);
    assert_eq!(
        back.item(s).unwrap().dynamics_solver(),
        e.scene.item(s).unwrap().dynamics_solver()
    );
    assert_eq!(
        back.item(body).unwrap().physics_body().unwrap().restitution,
        0.25
    );
}

/// Simulate, then scrub: the box falls and comes to rest on the ground;
/// its own transform (the setup pose) is never written.
#[test]
fn a_dropped_box_lands_on_the_ground() {
    let Drop { mut e, body, .. } = drop_scene();
    ok(&mut e, "operandi.physics.simulate");
    go_to(&mut e, 0);
    assert!(
        (height(&e, body) - 3.0).abs() < 1e-9,
        "the start frame shows the setup"
    );
    go_to(&mut e, 10);
    let falling = height(&e, body);
    assert!(falling < 3.0 && falling > 0.5, "falling: {falling}");
    go_to(&mut e, 100);
    let resting = height(&e, body);
    assert!(
        (resting - 0.5).abs() < 0.05,
        "resting on the ground: {resting}"
    );
    assert_eq!(
        e.scene.item(body).unwrap().transform.translation,
        dvec3(0., 3., 0.)
    );
}

/// The solver's Method picks AVBD: set by command, one undo step, saved
/// with the scene (left out while it is Rapier), and the box lands the
/// same way; a changed method makes the cache stale.
#[test]
fn the_avbd_method_drops_the_box_too() {
    use operandi_core::physics_items::SolverMethod;
    let Drop { mut e, body, .. } = drop_scene();
    let s = solver(&e);
    let plain = persistence::encode(&e.scene).unwrap();
    assert!(!String::from_utf8_lossy(&plain).contains("avbd"));
    ok(&mut e, "operandi.physics.simulate");
    ok(&mut e, "operandi.physics.solver.set attr:method value:avbd");
    e.physics_sync();
    assert_eq!(
        status(&e, 10),
        FrameStatus::Stale,
        "another solver, other frames"
    );
    let method = |e: &Editor| e.scene.item(s).unwrap().dynamics_solver().unwrap().method;
    assert_eq!(method(&e), SolverMethod::Avbd);
    let bytes = persistence::encode(&e.scene).unwrap();
    let version =
        |b: &[u8]| serde_json::from_slice::<serde_json::Value>(b).unwrap()["version"].clone();
    // A v96 build would drop the method: it needs 101 (review of #862).
    assert_eq!((version(&plain), version(&bytes)), (96.into(), 101.into()));
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(s).unwrap().dynamics_solver().unwrap().method,
        SolverMethod::Avbd
    );
    assert!(
        !err(
            &mut e,
            "operandi.physics.solver.set attr:method value:euler"
        )
        .is_empty()
    );
    ok(&mut e, "operandi.physics.simulate");
    go_to(&mut e, 100);
    let resting = height(&e, body);
    assert!(
        (resting - 0.5).abs() < 0.05,
        "resting on the ground: {resting}"
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(method(&e), SolverMethod::Rapier);
}

/// Scale is baked into the collider: a box scaled up 2x rests 1 m up.
#[test]
fn item_scale_is_baked_into_the_shape() {
    let Drop { mut e, body, .. } = drop_scene();
    e.scene.item_mut(body).unwrap().transform.scale = DVec3::splat(2.0);
    // A recorded change, so the setup is built again.
    ok(
        &mut e,
        &format!("operandi.physics.set item:{body} attr:friction value:0.6"),
    );
    ok(&mut e, "operandi.physics.simulate");
    go_to(&mut e, 100);
    let resting = height(&e, body);
    assert!(
        (resting - 1.0).abs() < 0.05,
        "resting on the ground: {resting}"
    );
}

/// A locator body takes its shape from its size setting.
#[test]
fn a_locator_body_uses_its_size() {
    let Drop { mut e, body, .. } = drop_scene();
    ok(&mut e, &format!("operandi.physics.remove item:{body}"));
    let loc = e.scene.add_locator().unwrap();
    e.scene.item_mut(loc).unwrap().transform.translation = dvec3(0., 2., 0.);
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{loc}"));
    ok(
        &mut e,
        &format!("operandi.physics.set item:{loc} attr:size value:0.4"),
    );
    ok(&mut e, "operandi.physics.simulate");
    go_to(&mut e, 100);
    let resting = height(&e, loc);
    assert!(
        resting > 0.05 && resting < 0.5,
        "a small body on the ground: {resting}"
    );
}

/// Live play simulates the frames it reaches; scrubbing alone doesn't.
#[test]
fn playing_steps_and_scrubbing_only_reads() {
    let Drop { mut e, body, .. } = drop_scene();
    go_to(&mut e, 20);
    assert!(
        (height(&e, body) - 3.0).abs() < 1e-9,
        "nothing simulated yet"
    );
    assert_eq!(status(&e, 20), FrameStatus::Missing);
    e.anim.playing = Some(false);
    for frame in 1..=20 {
        go_to(&mut e, frame);
    }
    e.anim.playing = None;
    assert_eq!(status(&e, 20), FrameStatus::Valid);
    assert!(height(&e, body) < 3.0);
}

/// Simulating never dirties the scene; a setup edit does, and makes the
/// cache stale.
#[test]
fn a_setup_edit_makes_the_cache_stale() {
    let Drop { mut e, body, .. } = drop_scene();
    let mark = e.history.history_mark;
    let undo = e.history.undo.len();
    ok(&mut e, "operandi.physics.simulate");
    assert_eq!((e.history.history_mark, e.history.undo.len()), (mark, undo));
    assert_eq!(status(&e, 30), FrameStatus::Valid);
    ok(
        &mut e,
        &format!("operandi.physics.set item:{body} attr:density value:500"),
    );
    e.physics_sync();
    assert_eq!(status(&e, 30), FrameStatus::Stale);
}

/// A kinematic body's key change leaves the frames before it valid (the
/// pusher holds still until its first key at frame 50).
#[test]
fn a_key_change_makes_frames_stale_from_that_frame_on() {
    let Drop { mut e, .. } = drop_scene();
    let pusher = add_box(&mut e, "Pusher", dvec3(-5., 0.5, 0.), DVec3::ONE);
    ok(
        &mut e,
        &format!("operandi.physics.makeKinematic item:{pusher}"),
    );
    ok(
        &mut e,
        &format!("operandi.key.add channel:{pusher}:pos.X frame:50 value:-5"),
    );
    ok(
        &mut e,
        &format!("operandi.key.add channel:{pusher}:pos.X frame:60 value:-4"),
    );
    ok(&mut e, "operandi.physics.simulate");
    assert_eq!(status(&e, 80), FrameStatus::Valid);
    ok(
        &mut e,
        &format!("operandi.key.add channel:{pusher}:pos.X frame:70 value:0"),
    );
    e.physics_sync();
    assert_eq!(status(&e, 10), FrameStatus::Valid, "before the change");
    assert_eq!(status(&e, 80), FrameStatus::Stale, "after the change");
}

/// Bake to Keys: position and rotation keys that follow the simulation,
/// the body becomes kinematic, one undo step brings it all back.
#[test]
fn bake_to_keys_is_one_undo_step() {
    let Drop { mut e, body, .. } = drop_scene();
    ok(&mut e, "operandi.physics.simulate");
    go_to(&mut e, 10);
    let simulated = height(&e, body);
    ok(&mut e, &format!("operandi.physics.bake item:{body}"));
    let role = e.scene.item(body).unwrap().physics_body().unwrap().role;
    assert_eq!(role, BodyRole::Kinematic);
    let key = animation::ChannelKey::new(body, "pos.Y");
    let curve = &e
        .scene
        .animation
        .channels
        .get(&key)
        .expect("pos.Y keys")
        .curve;
    assert!(curve.keys.len() >= 2);
    go_to(&mut e, 10);
    let baked = height(&e, body);
    assert!(
        (baked - simulated).abs() < 1e-3,
        "baked {baked} vs simulated {simulated}"
    );
    e.dispatch(Command::Undo).unwrap();
    assert!(!e.scene.animation.channels.contains_key(&key));
    let role = e.scene.item(body).unwrap().physics_body().unwrap().role;
    assert_eq!(role, BodyRole::Dynamic);
}

/// The cache is written next to the scene and read back on open; with
/// nothing cached the file goes away.
#[test]
fn the_cache_file_saves_and_loads() {
    let Drop { mut e, .. } = drop_scene();
    let dir = std::env::temp_dir().join(format!("operandi-physics-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("drop.opscene");
    persistence::save(&path, &e.scene).unwrap();
    ok(&mut e, "operandi.physics.simulate");
    e.physics_save_cache(&path).unwrap();
    let cache = physics_runtime::cache_path(&path);
    assert!(cache.exists());

    let mut opened = Editor {
        scene: persistence::load(&path).unwrap(),
        ..Editor::default()
    };
    opened.physics_load_cache(&path);
    opened.physics_sync();
    assert_eq!(status(&opened, 60), FrameStatus::Valid);

    ok(&mut e, "operandi.physics.clearCache");
    e.physics_save_cache(&path).unwrap();
    assert!(!cache.exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The query lists the solver, its cache and every body.
#[test]
fn the_query_lists_solvers_and_bodies() {
    let Drop {
        mut e,
        ground,
        body,
    } = drop_scene();
    let text = ok(&mut e, "operandi.physics.query").expect("an answer");
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["solvers"].as_array().unwrap().len(), 1);
    let bodies = v["bodies"].as_array().unwrap();
    let role = |id: u64| {
        bodies.iter().find(|b| b["item"] == id).unwrap()["type"]
            .as_str()
            .unwrap()
            .to_string()
    };
    assert_eq!(role(ground), "collider");
    assert_eq!(role(body), "dynamic");
}

/// Two solvers in one scene: each steps its own bodies, in the scene's
/// item order, and the query lists them in that order.
#[test]
fn two_solvers_step_their_own_bodies() {
    let Drop { mut e, body, .. } = drop_scene();
    let first = solver(&e);
    ok(&mut e, "operandi.physics.solver.add");
    let second = e.scene.dynamics_solvers().nth(1).unwrap().id;
    let other = add_box(&mut e, "Other", dvec3(3., 6., 0.), DVec3::ONE);
    ok(
        &mut e,
        &format!("operandi.physics.makeDynamic item:{other}"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.set item:{other} attr:solver value:{second}"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.solver.set item:{second} attr:end value:40"),
    );
    ok(&mut e, "operandi.physics.simulate");
    let bars = e.physics_cache_bars();
    assert_eq!(bars.len(), 2);
    for bar in &bars {
        assert!(bar.frames.iter().skip(1).all(|&f| f == FrameStatus::Valid));
    }
    go_to(&mut e, 30);
    assert!(height(&e, body) < 3.0 && height(&e, other) < 6.0);
    let text = ok(&mut e, "operandi.physics.query").unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    let ids: Vec<u64> = v["solvers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["item"].as_u64().unwrap())
        .collect();
    assert_eq!(ids, [first, second]);
    assert_eq!(v["solvers"][0]["output"], "transforms");
}

/// Hot path check (Jason's guardrail: no hot-path change without a before
/// and after measurement): `world_matrix` on a scene with nothing
/// simulated, 2000 items four deep. Run with
/// `cargo test --release -p operandi-core --test all physics_core::world_matrix_probe -- --ignored --nocapture`
/// here and with the same probe on the branch before (PR 612).
#[test]
#[ignore = "timing probe; see the doc comment"]
fn world_matrix_probe() {
    let mut e = Editor::default();
    let mut parent = None;
    for i in 0..2000 {
        let id = e.scene.add_locator().unwrap();
        let item = e.scene.item_mut(id).unwrap();
        item.transform.translation = dvec3(0.1, 0.2, 0.3);
        item.transform.rotation = dvec3(0.1, 0.0, 0.2);
        item.parent = if i % 4 == 0 { None } else { parent };
        parent = Some(id);
    }
    let ids: Vec<u64> = e.scene.items.iter().map(|i| i.id).collect();
    let rounds = 200;
    let mut sum = 0.0;
    let start = std::time::Instant::now();
    for _ in 0..rounds {
        for &id in &ids {
            sum += e.scene.world_matrix(id).unwrap().w_axis.x;
        }
    }
    let per_call = start.elapsed().as_nanos() as f64 / (rounds * ids.len()) as f64;
    println!("world_matrix: {per_call:.1} ns per call ({sum:.0})");
}
