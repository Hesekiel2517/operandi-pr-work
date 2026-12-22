//! Simulation rules on a Dynamics Solver, core side (physics_rules.rs):
//! the rule commands and what they refuse, a rule that wakes sleeping
//! particles near an item, rules the solver can't run reported on its
//! tab, and save and reopen as version 163. Names and the expression
//! language are Operandi's own provisional ones (PHYS-Q30).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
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

fn add_box(e: &mut Editor, name: &str, at: DVec3, size: f64) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(size))
        .unwrap()
        .into();
    item.transform.translation = at;
    item.id
}

/// Sleeping particles made on frames 1 to 3 around (0, 1, 0) that live
/// to the end, and a box Ember far off at (5, 1, 0). Gives the Particles
/// item and the solver.
fn sleeping() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    add_box(&mut e, "Ember", dvec3(5., 1., 0.), 0.1);
    e.scene.select_item(None);
    ok(&mut e, "operandi.physics.particles.add position:[0,1,0]");
    let s = e.scene.particle_systems().next().unwrap().id;
    let m = e.scene.particle_emitters().next().unwrap().id;
    for set in [
        "lifetime value:0",
        "end value:3",
        "speed value:0",
        "value name:sleep value:1",
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.emitter.set item:{m} attr:{set}"),
        );
    }
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    (e, s, solver)
}

fn rules(e: &Editor, solver: u64) -> Vec<physics_rules::SimRule> {
    e.scene
        .item(solver)
        .unwrap()
        .dynamics_solver()
        .unwrap()
        .rules
        .clone()
}

fn lowest(e: &mut Editor, s: u64, frame: i64) -> f64 {
    ok(e, &format!("operandi.physics.simulate frame:{frame}"));
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
    let shown = e.evaluated(Purpose::Final);
    let pts = &shown.item(s).unwrap().mesh.vertices;
    assert!(!pts.is_empty());
    pts.iter().map(|p| p.y).fold(f64::INFINITY, f64::min)
}

#[test]
fn rules_are_added_set_removed_and_checked() {
    let (mut e, s, solver) = sleeping();
    ok(
        &mut e,
        &format!("operandi.physics.rule.add target:{s} when:\"near(Ember) < 1\" set:sleep to:0"),
    );
    ok(
        &mut e,
        "operandi.physics.rule.add set:heat to:\"@heat + dt\"",
    );
    let r = rules(&e, solver);
    assert_eq!(r.len(), 2);
    assert_eq!(
        (
            r[0].target,
            r[0].when.as_str(),
            r[0].set.as_str(),
            r[0].to.as_str()
        ),
        (Some(s), "near(Ember) < 1", "sleep", "0")
    );
    ok(
        &mut e,
        "operandi.physics.rule.set index:2 attr:enable value:off",
    );
    ok(
        &mut e,
        &format!("operandi.physics.rule.set index:2 attr:target value:{s}"),
    );
    assert!(!rules(&e, solver)[1].enabled);
    assert_eq!(rules(&e, solver)[1].target, Some(s));
    ok(&mut e, "operandi.physics.rule.remove index:1");
    assert_eq!(rules(&e, solver).len(), 1);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(rules(&e, solver).len(), 2);
    for (line, says) in [
        (
            "operandi.physics.rule.set index:3 attr:to value:1",
            "no rule 3",
        ),
        (
            "operandi.physics.rule.set index:1 attr:to value:\"1 +\"",
            "To:",
        ),
        (
            "operandi.physics.rule.set index:1 attr:when value:\"@a = 1\"",
            "use ==",
        ),
        (
            "operandi.physics.rule.set index:1 attr:set value:age",
            "Set is",
        ),
        (
            "operandi.physics.rule.set index:1 attr:set value:stuck",
            "Set is",
        ),
        (
            "operandi.physics.rule.set index:1 attr:colour value:1",
            "Unknown rule part",
        ),
        (
            "operandi.physics.rule.add target:999999 set:a to:1",
            "target",
        ),
        ("operandi.physics.rule.remove", "index"),
    ] {
        let message = err(&mut e, line);
        assert!(message.contains(says), "{line}: {message}");
    }
    let q: Value = serde_json::from_str(
        &command_line::run_line(&mut e, "operandi.physics.query")
            .unwrap()
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    let listed = &q["solvers"][0]["rules"];
    assert_eq!(listed[0]["when"], "near(Ember) < 1");
    assert_eq!(listed[1]["index"], 2);
}

/// Without a rule the particles sleep in the air; a rule that wakes the
/// ones near Ember (moved onto them) lets them fall.
#[test]
fn a_rule_wakes_particles_near_an_item() {
    let (mut e, s, _) = sleeping();
    let still = lowest(&mut e, s, 20);
    assert!(still > 0.95, "asleep they stay: {still}");
    ok(
        &mut e,
        &format!("operandi.physics.rule.add target:{s} when:\"near(Ember) < 0.5\" set:sleep to:0"),
    );
    let ember = e.scene.items.iter().find(|i| i.name == "Ember").unwrap().id;
    e.scene.item_mut(ember).unwrap().transform.translation = dvec3(0., 1., 0.);
    let woke = lowest(&mut e, s, 20);
    assert!(woke < 0.5, "awake they fall: {woke}");
}

#[test]
fn rules_the_solver_cannot_run_are_reported() {
    let (mut e, s, solver) = sleeping();
    ok(&mut e, "operandi.physics.rule.add set:a to:1");
    ok(
        &mut e,
        &format!("operandi.physics.rule.add target:{s} to:\"near(Nobody)\""),
    );
    e.physics_sync();
    let problems = e.physics_problems(solver);
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with("Rule 1") && p.contains("pick a Target")),
        "{problems:?}"
    );
    assert!(
        problems
            .iter()
            .any(|p| p.starts_with("Rule 2") && p.contains("no item named Nobody")),
        "{problems:?}"
    );
}

#[test]
fn rules_save_as_version_163_and_older_files_refuse_them() {
    let (mut e, s, solver) = sleeping();
    let version = |e: &Editor| {
        let bytes = persistence::encode(&e.scene).unwrap();
        let doc: Value = serde_json::from_slice(&bytes).unwrap();
        (doc["version"].as_u64().unwrap(), doc, bytes)
    };
    assert_eq!(version(&e).0, 162, "values only");
    ok(
        &mut e,
        &format!("operandi.physics.rule.add target:{s} when:\"@y > 2\" set:remove to:1"),
    );
    let (v, mut doc, bytes) = version(&e);
    assert_eq!(v, 163);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(solver).unwrap().dynamics_solver().unwrap().rules,
        rules(&e, solver)
    );
    doc["version"] = 162.into();
    let older = serde_json::to_vec(&doc).unwrap();
    assert!(persistence::decode(&older).unwrap_err().contains("163"));
}

/// `posx(Item)` reads where the item is, sampled like `near()`: the
/// particles wake only where Ember stands at x = 0 (PHYS-Q37).
#[test]
fn a_rule_reads_where_an_item_is() {
    let rule = |e: &mut Editor, s: u64| {
        let line =
            format!("operandi.physics.rule.add target:{s} when:\"posx(Ember) < 1\" set:sleep to:0");
        ok(e, &line);
    };
    let (mut e, s, _) = sleeping();
    rule(&mut e, s);
    let still = lowest(&mut e, s, 20);
    assert!(still > 0.95, "Ember at x = 5: they sleep: {still}");
    let (mut e, s, _) = sleeping();
    let ember = e.scene.items.iter().find(|i| i.name == "Ember").unwrap().id;
    e.scene.item_mut(ember).unwrap().transform.translation = dvec3(0., 9., 0.);
    rule(&mut e, s);
    let woke = lowest(&mut e, s, 20);
    assert!(woke < 0.5, "Ember at x = 0: they fall: {woke}");
}

/// A rule on a dynamic body, or on the solver for all of them, reads and
/// writes the body's values: `active` 0 holds it in the air (PHYS-Q40).
#[test]
fn a_rule_holds_a_dynamic_body_in_the_air() {
    for on_solver in [false, true] {
        let mut e = Editor::default();
        let ground = add_box(&mut e, "Ground", dvec3(0., -0.5, 0.), 1.0);
        ok(
            &mut e,
            &format!("operandi.physics.makeCollider item:{ground}"),
        );
        let body = add_box(&mut e, "Box", dvec3(0., 3., 0.), 1.0);
        ok(&mut e, &format!("operandi.physics.makeDynamic item:{body}"));
        let solver = e.scene.dynamics_solvers().next().unwrap().id;
        let target = if on_solver { solver } else { body };
        ok(
            &mut e,
            &format!(
                "operandi.physics.rule.add target:{target} set:active to:\"if(frame < 20, 0, 1)\""
            ),
        );
        ok(&mut e, "operandi.physics.simulate frame:30");
        let height = |e: &mut Editor, frame: i64| {
            let t = e.scene.time.rate.tick_of(frame);
            e.set_current_time(t, false).unwrap();
            e.scene.world_matrix(body).unwrap().w_axis.y
        };
        assert!(
            (height(&mut e, 15) - 3.0).abs() < 1e-3,
            "held ({on_solver})"
        );
        assert!(height(&mut e, 30) < 2.9, "falls once let go ({on_solver})");
    }
}

/// Every Substep (PHYS-Q43): set by command, listed, saved as native
/// version 182 (older files refuse it), and refused on anything but
/// particles with a problem on the solver's tab.
#[test]
fn a_rule_runs_every_substep_and_saves_as_182() {
    let (mut e, s, solver) = sleeping();
    ok(
        &mut e,
        &format!("operandi.physics.rule.add target:{s} set:n to:\"@n + 1\" everySubstep:on"),
    );
    assert!(rules(&e, solver)[0].every_substep);
    let q: Value = serde_json::from_str(
        &command_line::run_line(&mut e, "operandi.physics.query")
            .unwrap()
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(q["solvers"][0]["rules"][0]["everySubstep"], true);
    e.physics_sync();
    assert!(e.physics_problems(solver).is_empty());
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 182);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(solver).unwrap().dynamics_solver().unwrap().rules,
        rules(&e, solver)
    );
    doc["version"] = 177.into();
    let older = serde_json::to_vec(&doc).unwrap();
    assert!(persistence::decode(&older).unwrap_err().contains("182"));
    ok(
        &mut e,
        &format!("operandi.physics.rule.set index:1 attr:target value:{solver}"),
    );
    e.physics_sync();
    let problems = e.physics_problems(solver);
    assert!(
        problems.iter().any(|p| p.contains("Every Substep")),
        "{problems:?}"
    );
}
