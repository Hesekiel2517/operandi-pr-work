//! Physics constraints, core side (physics stage 2): the Dynamics
//! Constraint item, its commands (constraint.add, constraint.set, glue),
//! save and reopen, and constraints simulated through the scene adapter.
//! Names and defaults are Operandi's own provisional ones (PHYS-Q11).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::physics_constraints::ConstraintType;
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

fn query(e: &mut Editor) -> Value {
    let answer = command_line::run_line(e, "operandi.physics.query")
        .expect("headless")
        .expect("answers")
        .expect("some JSON");
    serde_json::from_str(&answer).unwrap()
}

/// A box mesh item `size` across, centred at `at`.
fn add_box(e: &mut Editor, name: &str, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

fn select(e: &mut Editor, items: &[u64]) {
    e.scene.select_item(None);
    for &id in items {
        e.scene.toggle_item(id);
    }
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

fn position(e: &Editor, id: u64) -> DVec3 {
    e.scene.world_matrix(id).unwrap().w_axis.truncate()
}

fn constraints(e: &Editor) -> Vec<u64> {
    e.scene.physics_constraints().map(|i| i.id).collect()
}

/// Two dynamic boxes side by side at 3 m, a ceiling collider above them.
struct Pair {
    e: Editor,
    left: u64,
    right: u64,
    ceiling: u64,
}

fn pair() -> Pair {
    let mut e = Editor::default();
    let ceiling = add_box(&mut e, "Ceiling", dvec3(0., 4., 0.), dvec3(4., 1., 4.));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{ceiling}"),
    );
    let left = add_box(&mut e, "Left", dvec3(-0.5, 3., 0.), DVec3::ONE);
    let right = add_box(&mut e, "Right", dvec3(0.5, 3., 0.), DVec3::ONE);
    for id in [left, right] {
        ok(&mut e, &format!("operandi.physics.makeDynamic item:{id}"));
    }
    Pair {
        e,
        left,
        right,
        ceiling,
    }
}

/// Add with two bodies selected: a constraint between their centres,
/// first pick A and second B, selected, one undo step.
#[test]
fn add_joins_the_two_selected_bodies_in_one_undo_step() {
    let Pair {
        mut e, left, right, ..
    } = pair();
    select(&mut e, &[left, right]);
    ok(&mut e, "operandi.physics.constraint.add type:hinge");
    let [id] = constraints(&e)[..] else {
        panic!("one constraint")
    };
    let item = e.scene.item(id).unwrap();
    let c = item.physics_constraint().unwrap();
    assert_eq!(c.kind, ConstraintType::Hinge);
    assert_eq!((c.body_a, c.body_b), (Some(left), Some(right)));
    assert!(position(&e, id).distance(dvec3(0., 3., 0.)) < 1e-9);
    assert_eq!(e.scene.selection.item, Some(id));
    e.dispatch(Command::Undo).unwrap();
    assert!(constraints(&e).is_empty());
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(constraints(&e), vec![id]);
}

/// One body selected holds it to the world; nothing, non-bodies, or
/// three bodies are refused, and the scene is left alone.
#[test]
fn add_refuses_without_one_or_two_bodies() {
    let Pair {
        mut e,
        left,
        right,
        ceiling,
    } = pair();
    select(&mut e, &[left]);
    ok(&mut e, "operandi.physics.constraint.add type:ball");
    let id = constraints(&e)[0];
    let c = e.scene.item(id).unwrap().physics_constraint().unwrap();
    assert_eq!((c.body_a, c.body_b), (Some(left), None));

    let before = constraints(&e).len();
    select(&mut e, &[]);
    assert!(err(&mut e, "operandi.physics.constraint.add").contains("Select one"));
    select(&mut e, &[left, right, ceiling]);
    assert!(err(&mut e, "operandi.physics.constraint.add").contains("only one or two"));
    e.dispatch(Command::NewMesh).unwrap();
    let plain = e.scene.selection.item.unwrap();
    assert!(
        err(
            &mut e,
            &format!("operandi.physics.constraint.add bodyA:{plain}")
        )
        .contains("isn't a physics body")
    );
    assert!(
        err(
            &mut e,
            &format!("operandi.physics.constraint.add bodyA:{left} bodyB:{left}")
        )
        .contains("two different bodies")
    );
    assert!(err(&mut e, "operandi.physics.constraint.add type:rope").contains("type is"));
    assert_eq!(constraints(&e).len(), before);
}

/// Settings edit by command, out-of-range values are refused, and undo
/// puts them back.
#[test]
fn constraint_settings_edit_check_and_undo() {
    let Pair {
        mut e, left, right, ..
    } = pair();
    select(&mut e, &[left, right]);
    ok(&mut e, "operandi.physics.constraint.add type:slider");
    let id = constraints(&e)[0];
    let c = |e: &Editor| {
        e.scene
            .item(id)
            .unwrap()
            .physics_constraint()
            .unwrap()
            .clone()
    };
    ok(
        &mut e,
        "operandi.physics.constraint.set attr:limits value:on",
    );
    ok(
        &mut e,
        "operandi.physics.constraint.set attr:upper value:0.5",
    );
    ok(
        &mut e,
        "operandi.physics.constraint.set attr:breakForce value:5000",
    );
    ok(
        &mut e,
        "operandi.physics.constraint.set attr:bodyB value:world",
    );
    let now = c(&e);
    assert!(now.limited);
    assert_eq!(now.upper, 0.5);
    assert_eq!(now.break_force, Some(5000.0));
    assert_eq!(now.body_b, None);
    ok(
        &mut e,
        "operandi.physics.constraint.set attr:breakForce value:none",
    );
    assert_eq!(c(&e).break_force, None);

    assert!(
        err(
            &mut e,
            "operandi.physics.constraint.set attr:stiffness value:-1"
        )
        .contains("between 0")
    );
    assert!(
        err(
            &mut e,
            "operandi.physics.constraint.set attr:motorSpeed value:1e9"
        )
        .contains("Motor Speed")
    );
    assert!(err(&mut e, "operandi.physics.constraint.set attr:twist value:1").contains("Unknown"));
    assert!(
        err(
            &mut e,
            &format!("operandi.physics.constraint.set attr:bodyB value:{left}")
        )
        .contains("same item")
    );
    e.dispatch(Command::Undo).unwrap(); // breakForce none
    e.dispatch(Command::Undo).unwrap(); // bodyB world
    assert_eq!(c(&e).body_b, Some(right));
    assert_eq!(c(&e).break_force, Some(5000.0));
    // Setting a constraint setting with a body selected is refused.
    select(&mut e, &[left]);
    assert!(
        err(
            &mut e,
            "operandi.physics.constraint.set attr:limits value:off"
        )
        .contains("Select Dynamics Constraints")
    );
}

/// A constraint saves and reopens with every setting.
#[test]
fn constraints_save_and_reopen() {
    let Pair {
        mut e, left, right, ..
    } = pair();
    select(&mut e, &[left, right]);
    ok(&mut e, "operandi.physics.constraint.add type:spring");
    ok(
        &mut e,
        "operandi.physics.constraint.set attr:stiffness value:250",
    );
    ok(
        &mut e,
        "operandi.physics.constraint.set attr:restLength value:0.75",
    );
    ok(
        &mut e,
        "operandi.physics.constraint.set attr:breakTorque value:900",
    );
    let id = constraints(&e)[0];
    let bytes = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&bytes).unwrap();
    let saved = back.item(id).unwrap();
    assert!(saved.is_physics_constraint());
    assert_eq!(
        saved.physics_constraint(),
        e.scene.item(id).unwrap().physics_constraint()
    );
    assert_eq!(saved.physics_constraint().unwrap().rest_length, Some(0.75));
}

/// A box held to the world by a ball joint 1 m to its side swings down
/// and keeps 1 m from the joint, and the constraint item rides with it.
#[test]
fn a_ball_joint_holds_a_swinging_box() {
    let mut e = Editor::default();
    let bob = add_box(&mut e, "Bob", dvec3(1., 3., 0.), dvec3(0.2, 0.2, 0.2));
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{bob}"));
    select(&mut e, &[bob]);
    ok(&mut e, "operandi.physics.constraint.add type:ball");
    let id = constraints(&e)[0];
    // Move the joint to (0, 3, 0): the box swings about it.
    e.scene.item_mut(id).unwrap().transform.translation = dvec3(0., 3., 0.);
    ok(
        &mut e,
        "operandi.physics.constraint.set attr:collide value:off",
    );
    // A 1 m pendulum swings to the bottom in about a quarter of its 2 s
    // period: half a second, frame 12 at 24 fps.
    ok(&mut e, "operandi.physics.simulate frame:12");
    go_to(&mut e, 12);
    let p = position(&e, bob);
    assert!(p.y < 2.3, "swung down: {p}");
    assert!(
        (p.distance(dvec3(0., 3., 0.)) - 1.0).abs() < 0.05,
        "kept its distance: {p}"
    );
    // The joint is on body A: its item rides along with the box.
    let joint = position(&e, id);
    assert!(joint.distance(dvec3(0., 3., 0.)) < 0.05, "joint: {joint}");
    // The scene's own transforms are never written.
    assert_eq!(
        e.scene.item(bob).unwrap().transform.translation,
        dvec3(1., 3., 0.)
    );
}

/// Glue joins touching selected bodies (one undo step), skips pairs glued
/// already, and a box glued under a ceiling hangs there.
#[test]
fn glue_joins_touching_bodies_and_holds_them() {
    let Pair {
        mut e,
        left,
        right,
        ceiling,
    } = pair();
    // Left and right touch each other; the ceiling's bottom is at 3.5,
    // where both boxes' tops are.
    select(&mut e, &[left, right, ceiling]);
    ok(&mut e, "operandi.physics.glue");
    let glued = constraints(&e);
    assert_eq!(glued.len(), 3, "three touching pairs");
    for &id in &glued {
        let item = e.scene.item(id).unwrap();
        assert!(item.name.starts_with("Glue"));
        assert_eq!(
            item.physics_constraint().unwrap().kind,
            ConstraintType::Fixed
        );
    }
    select(&mut e, &[left, right, ceiling]);
    assert!(err(&mut e, "operandi.physics.glue").contains("glued already"));
    ok(&mut e, "operandi.physics.simulate frame:24");
    go_to(&mut e, 24);
    for id in [left, right] {
        assert!(position(&e, id).y > 2.95, "hangs from the ceiling");
    }
    e.dispatch(Command::Undo).unwrap();
    assert!(constraints(&e).is_empty(), "one undo step");
    select(&mut e, &[left]);
    assert!(err(&mut e, "operandi.physics.glue").contains("at least two"));
}

/// Bodies apart are not glued; a larger distance reaches them.
#[test]
fn glue_distance_reaches_bodies_apart() {
    let mut e = Editor::default();
    let a = add_box(&mut e, "A", dvec3(0., 0., 0.), DVec3::ONE);
    let b = add_box(&mut e, "B", dvec3(1.1, 0., 0.), DVec3::ONE);
    for id in [a, b] {
        ok(&mut e, &format!("operandi.physics.makeDynamic item:{id}"));
    }
    select(&mut e, &[a, b]);
    assert!(err(&mut e, "operandi.physics.glue").contains("touch"));
    ok(&mut e, "operandi.physics.glue distance:0.2");
    assert_eq!(constraints(&e).len(), 1);
    assert!(err(&mut e, "operandi.physics.glue distance:-1").contains("distance"));
}

/// A weak glue breaks under the box's weight and the box falls; the
/// query says it broke. A strong one holds.
#[test]
fn glue_breaks_past_its_break_force() {
    for (force, breaks) in [(5.0, true), (1.0e6, false)] {
        let Pair {
            mut e,
            left,
            ceiling,
            ..
        } = pair();
        select(&mut e, &[left, ceiling]);
        ok(&mut e, "operandi.physics.glue");
        let id = constraints(&e)[0];
        ok(
            &mut e,
            &format!("operandi.physics.constraint.set item:{id} attr:breakForce value:{force}"),
        );
        ok(&mut e, "operandi.physics.simulate frame:24");
        go_to(&mut e, 24);
        let fell = position(&e, left).y < 2.5;
        assert_eq!(fell, breaks, "break force {force}");
        let q = query(&mut e);
        let c = &q["constraints"][0];
        assert_eq!(c["item"], id);
        assert_eq!(c["broken"], breaks);
    }
}

/// The query lists every constraint with its settings.
#[test]
fn the_query_lists_constraints() {
    let Pair {
        mut e, left, right, ..
    } = pair();
    select(&mut e, &[left, right]);
    ok(&mut e, "operandi.physics.constraint.add type:hinge");
    ok(
        &mut e,
        "operandi.physics.constraint.set attr:motor value:on",
    );
    let q = query(&mut e);
    let c = &q["constraints"][0];
    assert_eq!(c["type"], "hinge");
    assert_eq!(c["bodyA"], left);
    assert_eq!(c["bodyB"], right);
    assert_eq!(c["motor"], true);
    assert_eq!(c["broken"], false);
}

/// A hinge's Body B that belongs to no solver is reported, and the rest
/// of the scene still simulates.
#[test]
fn a_constraint_to_a_removed_body_is_reported() {
    let Pair {
        mut e, left, right, ..
    } = pair();
    select(&mut e, &[left, right]);
    ok(&mut e, "operandi.physics.constraint.add type:hinge");
    ok(&mut e, &format!("operandi.physics.remove item:{right}"));
    e.physics_sync();
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    let problems = e.physics_problems(solver);
    assert!(
        problems.iter().any(|p| p.contains("Body B")),
        "{problems:?}"
    );
    ok(&mut e, "operandi.physics.simulate frame:10");
    go_to(&mut e, 10);
    assert!(position(&e, left).y < 3.0, "the left box still falls");
}
