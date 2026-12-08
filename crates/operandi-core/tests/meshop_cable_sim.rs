//! Cable Sim as a Mesh Stack op (`cable.sim`, from qkCableKit): Simulate
//! bakes into the step, playback follows the scene time.
use crate::mesh_stack_tools::{add, with_base};
use glam::DVec3;
use operandi_core::mesh_stack::{MeshStack, OpStatus};
use operandi_core::meshop_cable_sim::simulate;
use operandi_core::*;
use serde_json::json;

/// A mesh holding one line through `pts`.
fn line_mesh(pts: &[DVec3]) -> Mesh {
    let mut m = Mesh::default();
    m.vertices.extend_from_slice(pts);
    let ids: Vec<u32> = (0..pts.len() as u32).collect();
    m = curve_commands::make_curve(&m, &ids, false).unwrap().0;
    m.attributes.representations[0] = PolygonRepresentation::Polyline {
        closed: false,
        curve: CurveKind::Line,
    };
    m
}

/// A slack cable from clamp A (at the origin) to clamp B (0.3 m along X),
/// drawn sagging `sag` below the clamps.
fn cable(sag: f64) -> Mesh {
    let pts: Vec<DVec3> = (0..=20)
        .map(|i| {
            let u = i as f64 / 20.;
            DVec3::new(0.005 + 0.29 * u, -sag * 4. * u * (1. - u), 0.)
        })
        .collect();
    line_mesh(&pts)
}

fn new_item(e: &mut Editor, mesh: Mesh) -> u64 {
    e.scene.new_mesh().unwrap();
    let id = e.scene.items.last().unwrap().id;
    e.scene.item_mut(id).unwrap().mesh = mesh.into();
    id
}

/// The cable item with a Cable Sim step, two 2 cm clamps, and the step.
fn setup(sag: f64) -> (Editor, u64, u64, mesh_stack_editor::OpRef) {
    let (mut e, id) = with_base(cable(sag));
    new_item(
        &mut e,
        cube_geometry(DVec3::ZERO, DVec3::splat(0.02)).unwrap(),
    );
    let b = new_item(
        &mut e,
        cube_geometry(DVec3::new(0.3, 0., 0.), DVec3::splat(0.02)).unwrap(),
    );
    let op = add(
        &mut e,
        id,
        "cable.sim",
        json!({ "samples": 8, "frameEnd": 8, "radius": 0.003 }),
    );
    (e, id, b, op)
}

fn run(e: &mut Editor, op: mesh_stack_editor::OpRef) {
    let line = format!("cable.simulate deformer:op:{}:{}", op.item, op.op);
    command_line::run_line(e, &line).expect("headless").unwrap();
}

fn result(e: &Editor, id: u64) -> (Mesh, Vec<OpStatus>) {
    let r = e
        .mesh_stack
        .current(&e.scene, e.scene.item(id).unwrap())
        .unwrap();
    ((*r.mesh).clone(), r.statuses)
}

fn ends(m: &Mesh) -> (DVec3, DVec3) {
    let v = &m.faces[0].vertices;
    (
        m.vertices[v[0] as usize],
        m.vertices[v[v.len() - 1] as usize],
    )
}

fn lowest(m: &Mesh) -> f64 {
    m.vertices.iter().map(|p| p.y).fold(f64::INFINITY, f64::min)
}

fn set(e: &mut Editor, op: mesh_stack_editor::OpRef, values: serde_json::Value) {
    let values = values.as_object().unwrap().clone();
    e.dispatch(Command::MeshOpSet { op, values }).unwrap();
}

#[test]
fn cable_sim_without_a_bake_passes_through_and_asks_for_simulate() {
    let (e, id, _, _) = setup(0.02);
    let (m, s) = result(&e, id);
    assert_eq!(m, cable(0.02));
    assert!(
        matches!(s.last(), Some(OpStatus::Noted(n)) if n[0].text.contains("Simulate")),
        "{s:?}"
    );
}

#[test]
fn cable_sim_pins_both_ends_and_plays_the_bake_back() {
    let (mut e, id, _, op) = setup(0.02);
    let report = simulate(&e.scene, id, op.op, true).unwrap();
    assert!(report.cache.is_none(), "Check Pins writes nothing");
    assert_eq!(
        report
            .lines
            .iter()
            .filter(|l| l.starts_with("Pin: end"))
            .count(),
        2,
        "{:?}",
        report.lines
    );
    run(&mut e, op);
    let (m, s) = result(&e, id);
    assert_eq!(s.last(), Some(&OpStatus::Ok), "{s:?}");
    assert_eq!(m.faces.len(), 1, "one cable, the drawn curve goes");
    assert!(m.is_polyline(0));
    let (a, b) = ends(&m);
    assert!(a.distance(DVec3::new(0.005, 0., 0.)) < 1e-4, "{a}");
    assert!(b.distance(DVec3::new(0.295, 0., 0.)) < 1e-4, "{b}");
    assert!(
        lowest(&m) < -0.02,
        "gravity sags the cable below its drawing"
    );
    let r = &m.attributes.point_weights["cable_sim_radius"];
    assert!(r.values().all(|&mm| (mm - 3.).abs() < 1e-4), "radius in mm");
    assert!(m.attributes.point_colors.contains_key("cable_normal"));
}

/// A straight 30 cm cable held only by clamp A: it hangs down.
fn cantilever() -> (Editor, u64, mesh_stack_editor::OpRef) {
    let pts: Vec<DVec3> = (0..=20)
        .map(|i| DVec3::new(0.005 + 0.3 * i as f64 / 20., 0., 0.))
        .collect();
    let (mut e, id) = with_base(line_mesh(&pts));
    new_item(
        &mut e,
        cube_geometry(DVec3::ZERO, DVec3::splat(0.02)).unwrap(),
    );
    let op = add(
        &mut e,
        id,
        "cable.sim",
        json!({ "samples": 4, "frameEnd": 4, "radius": 0.003 }),
    );
    (e, id, op)
}

#[test]
fn cable_sim_lies_on_a_floor_instead_of_passing_through() {
    // The floor's top is 8 mm below the cable's axis: it falls 5 mm.
    let top = -0.008;
    let floor =
        cube_geometry(DVec3::new(0.15, top - 0.005, 0.), DVec3::new(1., 0.01, 0.2)).unwrap();
    let (mut e, id, op) = cantilever();
    run(&mut e, op);
    assert!(
        lowest(&result(&e, id).0) < top - 0.02,
        "without a floor it hangs"
    );
    let (mut e, id, op) = cantilever();
    new_item(&mut e, floor);
    run(&mut e, op);
    let (m, s) = result(&e, id);
    assert_eq!(s.last(), Some(&OpStatus::Ok), "{s:?}");
    let low = lowest(&m);
    assert!(low > top + 0.003 - 5e-4, "rests on the floor: {low}");
    assert!(low < top + 0.003 + 2e-3, "and touches it: {low}");
    // Collide off: through it again.
    set(&mut e, op, json!({ "collide": false }));
    run(&mut e, op);
    assert!(lowest(&result(&e, id).0) < top - 0.02);
}

#[test]
fn cable_sim_follows_an_animated_clamp_over_time() {
    let (mut e, id, b, op) = setup(0.02);
    let ok = |e: &mut Editor, text: &str| {
        command_line::run_line(e, text).expect("headless").unwrap();
    };
    ok(&mut e, &format!("operandi.key.set channels:{b}:pos.Y"));
    ok(&mut e, "operandi.time.set frame:8");
    let mut t = e.scene.item(b).unwrap().transform.clone();
    t.translation.y = -0.1;
    e.dispatch(Command::ItemTransform {
        item: b,
        transform: t,
    })
    .unwrap();
    ok(&mut e, &format!("operandi.key.set channels:{b}:pos.Y"));
    ok(&mut e, "operandi.time.set frame:0");
    run(&mut e, op);
    let (_, end0) = ends(&result(&e, id).0);
    assert!(end0.distance(DVec3::new(0.295, 0., 0.)) < 1e-4, "{end0}");
    ok(&mut e, "operandi.time.set frame:8");
    let (start, end8) = ends(&result(&e, id).0);
    assert!(
        end8.distance(DVec3::new(0.295, -0.1, 0.)) < 1e-3,
        "the end rides the clamp: {end8}"
    );
    assert!(start.distance(DVec3::new(0.005, 0., 0.)) < 1e-4);
    // Progress input: the bake at 0 % whatever the time.
    set(&mut e, op, json!({ "inputMode": 1, "progress": 0.0 }));
    assert!(ends(&result(&e, id).0).1.distance(end0) < 1e-6);
}

#[test]
fn cable_sim_bake_saves_with_the_scene_and_undoes() {
    let (mut e, id, _, op) = setup(0.02);
    run(&mut e, op);
    let stack = e.scene.item(id).unwrap().mesh_stack.clone().unwrap();
    let reopened: MeshStack =
        serde_json::from_str(&serde_json::to_string(&stack).unwrap()).unwrap();
    assert_eq!(reopened, stack, "the bake survives save and reopen");
    let played = result(&e, id).0;
    e.dispatch(Command::Undo).unwrap();
    let values = e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap().ops[0]
        .kind
        .values();
    assert_eq!(values["cache"], json!(null), "one undo step");
    assert_ne!(result(&e, id).0, played);
}

#[test]
fn cable_sim_growth_trims_the_played_cable() {
    let (mut e, id, _, op) = setup(0.02);
    run(&mut e, op);
    let full: f64 = {
        let m = result(&e, id).0;
        let v = &m.faces[0].vertices;
        v.windows(2)
            .map(|w| m.vertices[w[0] as usize].distance(m.vertices[w[1] as usize]))
            .sum()
    };
    set(&mut e, op, json!({ "growth": 0.5, "outputType": 0 }));
    let m = result(&e, id).0;
    let v = &m.faces[0].vertices;
    let half: f64 = v
        .windows(2)
        .map(|w| m.vertices[w[0] as usize].distance(m.vertices[w[1] as usize]))
        .sum();
    assert!((half / full - 0.5).abs() < 0.02, "{half} of {full}");
}

#[test]
fn cable_sim_refuses_what_it_cannot_bake() {
    // Nothing to pin to.
    let (mut e, id) = with_base(cable(0.02));
    let op = add(
        &mut e,
        id,
        "cable.sim",
        json!({ "samples": 4, "frameEnd": 4 }),
    );
    let line = format!("cable.simulate deformer:op:{}:{}", op.item, op.op);
    let err = command_line::run_line(&mut e, &line).expect("headless");
    assert!(err.is_err_and(|e| e.to_string().contains("pinned")));
    // Not a Cable Sim.
    let twist = add(&mut e, id, "deform.twist.item", json!({}));
    let line = format!("cable.simulate deformer:op:{}:{}", twist.item, twist.op);
    assert!(
        command_line::run_line(&mut e, &line)
            .expect("headless")
            .is_err()
    );
    // Start and End the same.
    set(&mut e, op, json!({ "frameEnd": 0 }));
    assert!(simulate(&e.scene, id, op.op, false).is_err());
}

/// The cable of [`setup`] with a Goal morph that pushes its middle 5 cm
/// along +Z.
fn goal_setup(mode: u32) -> (Editor, u64, mesh_stack_editor::OpRef) {
    let mut m = cable(0.02);
    let n = m.vertices.len();
    let morph = (0..n as u32)
        .map(|i| {
            let u = i as f64 / (n - 1) as f64;
            (
                i,
                DVec3::new(0., 0., 0.05 * (std::f64::consts::PI * u).sin()),
            )
        })
        .collect();
    m.attributes
        .relative_morphs
        .insert("cable_goal".into(), morph);
    let (mut e, id) = with_base(m);
    new_item(
        &mut e,
        cube_geometry(DVec3::ZERO, DVec3::splat(0.02)).unwrap(),
    );
    new_item(
        &mut e,
        cube_geometry(DVec3::new(0.3, 0., 0.), DVec3::splat(0.02)).unwrap(),
    );
    let op = add(
        &mut e,
        id,
        "cable.sim",
        json!({ "samples": 8, "frameEnd": 8, "radius": 0.003,
                "goalMode": mode, "goalStrength": 1.0 }),
    );
    (e, id, op)
}

fn widest_z(m: &Mesh) -> f64 {
    m.vertices.iter().map(|p| p.z.abs()).fold(0., f64::max)
}

#[test]
fn cable_sim_goal_morph_pulls_the_cable_at_the_far_end_of_the_range() {
    let (mut e, id, op) = goal_setup(2);
    let report = simulate(&e.scene, id, op.op, false).unwrap();
    assert!(
        report.lines.iter().any(|l| l.contains("Goal from morph")
            && l.contains("Hold")
            && l.contains("End Frame")),
        "{:?}",
        report.lines
    );
    run(&mut e, op);
    let ok = |e: &mut Editor, text: &str| {
        command_line::run_line(e, text).expect("headless").unwrap();
    };
    ok(&mut e, "operandi.time.set frame:8");
    let (m, s) = result(&e, id);
    assert_eq!(s.last(), Some(&OpStatus::Ok), "{s:?}");
    let far = widest_z(&m);
    assert!(
        far > 0.01,
        "Hold keeps the cable in the morph's fold: {far}"
    );
    let (a, b) = ends(&m);
    assert!(
        a.distance(DVec3::new(0.005, 0., 0.)) < 1e-4,
        "pins hold: {a}"
    );
    assert!(
        b.distance(DVec3::new(0.295, 0., 0.)) < 1e-4,
        "pins hold: {b}"
    );
    ok(&mut e, "operandi.time.set frame:0");
    let near = widest_z(&result(&e, id).0);
    assert!(
        near < 0.5 * far,
        "the goal fades towards the Rest Frame: {near} vs {far}"
    );

    // Goal off: the morph is ignored and the cable stays in its plane.
    set(&mut e, op, json!({ "goalMode": 0 }));
    let report = simulate(&e.scene, id, op.op, false).unwrap();
    assert!(!report.lines.iter().any(|l| l.contains("Goal")));
    run(&mut e, op);
    ok(&mut e, "operandi.time.set frame:8");
    assert!(widest_z(&result(&e, id).0) < 1e-3);
}

#[test]
fn cable_sim_goal_hint_lets_go_before_storing() {
    let (mut e, id, op) = goal_setup(1);
    let report = simulate(&e.scene, id, op.op, false).unwrap();
    assert!(
        report.lines.iter().any(|l| l.contains("mode Hint")),
        "{:?}",
        report.lines
    );
    run(&mut e, op);
    let (_, s) = result(&e, id);
    assert_eq!(s.last(), Some(&OpStatus::Ok), "{s:?}");
}

/// [`setup`] with clamp B keyed from Y 0 at frame 0 to -0.1 at frame 8.
fn driven() -> (Editor, u64, u64, mesh_stack_editor::OpRef) {
    let (mut e, id, b, op) = setup(0.02);
    let ok = |e: &mut Editor, text: &str| {
        command_line::run_line(e, text).expect("headless").unwrap();
    };
    ok(&mut e, &format!("operandi.key.set channels:{b}:pos.Y"));
    ok(&mut e, "operandi.time.set frame:8");
    let mut t = e.scene.item(b).unwrap().transform.clone();
    t.translation.y = -0.1;
    e.dispatch(Command::ItemTransform {
        item: b,
        transform: t,
    })
    .unwrap();
    ok(&mut e, &format!("operandi.key.set channels:{b}:pos.Y"));
    ok(&mut e, "operandi.time.set frame:0");
    (e, id, b, op)
}

#[test]
fn cable_sim_driver_spreads_the_samples_and_plays_the_bake_back() {
    let (mut e, id, b, op) = driven();
    set(
        &mut e,
        op,
        json!({ "driverItem": b, "driverChannel": "pos.Y", "inputMode": 2 }),
    );
    let report = simulate(&e.scene, id, op.op, false).unwrap();
    let (d0, d1) = report.driver.expect("the driver's range");
    assert!(d0.abs() < 1e-9 && (d1 + 0.1).abs() < 1e-9, "{d0} {d1}");
    let times = &report.cache.as_ref().unwrap().times;
    let fps = e.scene.time.rate.as_f64();
    assert!(times[0].abs() < 1e-9 && (times[8] - 8. / fps).abs() < 1e-9);
    assert!(times.windows(2).all(|w| w[1] > w[0]), "{times:?}");
    run(&mut e, op);
    let values = e.scene.item(id).unwrap().mesh_stack.as_ref().unwrap().ops[0]
        .kind
        .values();
    assert!((values["driverEnd"].as_f64().unwrap() + 0.1).abs() < 1e-9);

    // Playback reads the driver, not the time: at frame 0 move clamp B
    // halfway by hand, and the cable's end follows.
    let mut t = e.scene.item(b).unwrap().transform.clone();
    t.translation.y = -0.05;
    e.dispatch(Command::ItemTransform {
        item: b,
        transform: t,
    })
    .unwrap();
    let (m, s) = result(&e, id);
    assert_eq!(s.last(), Some(&OpStatus::Ok), "{s:?}");
    let (_, end) = ends(&m);
    assert!(
        end.distance(DVec3::new(0.295, -0.05, 0.)) < 2e-3,
        "the end follows the driver: {end}"
    );
}

#[test]
fn cable_sim_driver_must_change_monotonically() {
    let (mut e, id, b, op) = setup(0.02);
    set(
        &mut e,
        op,
        json!({ "driverItem": b, "driverChannel": "pos.Y" }),
    );
    let err = simulate(&e.scene, id, op.op, false).err().unwrap();
    assert!(err.to_string().contains("monotonically"), "{err}");
    set(&mut e, op, json!({ "driverChannel": "nonsense" }));
    let err = simulate(&e.scene, id, op.op, false).err().unwrap();
    assert!(
        err.to_string().contains("pos.Y"),
        "lists the channels: {err}"
    );
    // Input Driver without a driver: refused at Simulate.
    set(&mut e, op, json!({ "driverItem": 0, "inputMode": 2 }));
    let err = simulate(&e.scene, id, op.op, false).err().unwrap();
    assert!(err.to_string().contains("Driver"), "{err}");
}

#[test]
fn cable_sim_bake_can_be_stopped_and_reports_progress() {
    use operandi_core::meshop_cable_sim::{BakeWatch, simulate_watched};
    let (e, id, _, op) = setup(0.02);
    let watch = BakeWatch::default();
    let report = simulate_watched(&e.scene, id, op.op, false, Some(&watch)).unwrap();
    assert!(report.cache.is_some());
    assert!((watch.fraction() - 1.).abs() < 1e-6, "{}", watch.fraction());
    let watch = BakeWatch::default();
    watch.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    let err = simulate_watched(&e.scene, id, op.op, false, Some(&watch))
        .err()
        .unwrap();
    assert!(err.to_string().contains("stopped"), "{err}");
}
