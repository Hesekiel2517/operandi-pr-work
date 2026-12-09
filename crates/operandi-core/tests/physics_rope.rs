//! Ropes and soft bodies, core side (physics stage 6b): a polyline made
//! cloth hangs as a rope from its pin, Make Soft Body's settings, a soft
//! box landing on a collider keeps its shape, the new settings with undo,
//! checks, query and save/reopen (left out of the file at their
//! defaults). Names and defaults are provisional (PHYS-Q17).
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

fn answer(e: &mut Editor, text: &str) -> Value {
    let answer = command_line::run_line(e, text)
        .expect("headless")
        .expect("answers")
        .expect("some JSON");
    serde_json::from_str(&answer).unwrap()
}

fn go_to(e: &mut Editor, frame: i64) {
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

/// The shown points of item `id` in world space.
fn shown_world(e: &Editor, id: u64) -> Vec<DVec3> {
    let world = e.scene.world_matrix(id).unwrap();
    e.evaluated(Purpose::Final)
        .item(id)
        .unwrap()
        .mesh
        .vertices
        .iter()
        .map(|p| world.transform_point3(*p))
        .collect()
}

/// An open polyline of 11 points, 1 m along X from `at`.
fn add_rope(e: &mut Editor, at: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let vertices = (0..11).map(|i| dvec3(i as f64 / 10.0, 0., 0.)).collect();
    let mut mesh = Mesh {
        vertices,
        faces: vec![Face {
            vertices: (0..11).collect(),
            uv: None,
            material: "Default".into(),
            smooth: false,
            part: None,
            material_label: None,
        }]
        .into(),
        ..Default::default()
    };
    mesh.attributes.representations = vec![PolygonRepresentation::Polyline {
        closed: false,
        curve: CurveKind::Line,
    }];
    mesh.validate().unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = "Rope".into();
    item.mesh = mesh.into();
    item.transform.translation = at;
    item.id
}

fn add_box(e: &mut Editor, name: &str, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

#[test]
fn a_polyline_made_cloth_hangs_as_a_rope() {
    let mut e = Editor::default();
    let rope = add_rope(&mut e, dvec3(0., 2., 0.));
    ok(&mut e, &format!("operandi.physics.cloth.make item:{rope}"));
    ok(
        &mut e,
        &format!("operandi.physics.cloth.pin item:{rope} points:[0]"),
    );
    ok(&mut e, "operandi.physics.simulate frame:36");
    go_to(&mut e, 36);
    let points = shown_world(&e, rope);
    assert!(
        points[0].distance(dvec3(0., 2., 0.)) < 1e-4,
        "the pin holds"
    );
    let end = points[10];
    assert!(end.y < 1.6, "the free end fell: {end:?}");
    let reach = end.distance(points[0]);
    assert!(reach > 0.9 && reach < 1.05, "about its length: {reach}");
}

#[test]
fn a_soft_box_lands_on_a_collider_and_keeps_its_shape() {
    let mut e = Editor::default();
    let floor = add_box(&mut e, "Floor", dvec3(0., -0.25, 0.), dvec3(4., 0.5, 4.));
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{floor}"),
    );
    let soft = add_box(&mut e, "Soft", dvec3(0., 1.0, 0.), dvec3(0.5, 0.5, 0.5));
    ok(
        &mut e,
        &format!("operandi.physics.cloth.make item:{soft} preset:softBody"),
    );
    let c = e.scene.item(soft).unwrap().cloth().unwrap().clone();
    assert_eq!(c.shape, 0.5);
    ok(&mut e, "operandi.physics.simulate frame:36");
    go_to(&mut e, 36);
    let points = shown_world(&e, soft);
    let (lo, hi) = points.iter().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    );
    let size = hi - lo;
    assert!(lo.y > -0.03 && lo.y < 0.1, "it rests on the floor: {lo:?}");
    for (axis, s) in [("x", size.x), ("y", size.y), ("z", size.z)] {
        assert!((s - 0.5).abs() < 0.08, "its {axis} size stays: {size:?}");
    }
}

#[test]
fn keep_shape_and_mass_per_length_undo_save_and_query() {
    let mut e = Editor::default();
    let rope = add_rope(&mut e, DVec3::ZERO);
    ok(&mut e, &format!("operandi.physics.cloth.make item:{rope}"));
    // At their defaults they stay out of the file.
    let doc: Value = serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
    let text = doc.to_string();
    assert!(!text.contains("\"shape\""), "Keep Shape 0 is left out");
    assert!(!text.contains("massPerLength"), "the default is left out");

    ok(
        &mut e,
        &format!("operandi.physics.cloth.set item:{rope} attr:shape value:0.8"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.cloth.set item:{rope} attr:massPerLength value:0.2"),
    );
    let c = e.scene.item(rope).unwrap().cloth().unwrap().clone();
    assert_eq!((c.shape, c.mass_per_length), (0.8, 0.2));
    let q = answer(&mut e, "operandi.physics.query");
    let cloth = &q["cloths"][0];
    assert_eq!(cloth["shape"], 0.8, "{q}");
    assert_eq!(cloth["massPerLength"], 0.2);

    let back = persistence::decode(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert_eq!(back.item(rope).unwrap().cloth(), Some(&c));

    e.dispatch(Command::Undo).unwrap();
    assert_eq!(
        e.scene.item(rope).unwrap().cloth().unwrap().mass_per_length,
        physics_cloth::MASS_PER_LENGTH
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.item(rope).unwrap().cloth().unwrap().shape, 0.0);

    for bad in ["attr:shape value:1.5", "attr:massPerLength value:0"] {
        assert!(
            err(
                &mut e,
                &format!("operandi.physics.cloth.set item:{rope} {bad}")
            )
            .contains("between"),
            "{bad}"
        );
    }
    assert!(err(&mut e, "operandi.physics.cloth.make preset:jelly").contains("preset"));
}
