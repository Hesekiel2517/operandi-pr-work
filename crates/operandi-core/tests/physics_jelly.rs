//! Jelly, the elastic Material Body type (physics_continua.rs): a jelly
//! block lands and keeps its shape where sand spreads, its presets fill in
//! its values, making it is one undo step, and a scene with one saves as
//! its own file version (`scene-features/jelly.feature`) that older files
//! refuse. Values are Operandi's own (PHYS-Q20).
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::physics_continua::ContinuumKind;
use operandi_core::*;
use serde_json::Value;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

/// A 0.4 m cube at y = 0.8 made `kind`, in a small domain whose floor
/// it lands on.
fn body(kind: &str) -> (Editor, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.4))
        .unwrap()
        .into();
    item.transform.translation = dvec3(0., 0.8, 0.);
    let id = item.id;
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{id} type:{kind}"),
    );
    for setting in [
        "grow value:off",
        "domain value:[-0.8,0,-0.8,0.8,1.2,0.8]",
        "resolution value:0.05",
        "pushBodies value:off",
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.continuum.set item:{id} attr:{setting}"),
        );
    }
    (e, id)
}

/// The world-space points item `id` shows at `frame`, simulating to it.
fn points_at(e: &mut Editor, id: u64, frame: i64) -> Vec<DVec3> {
    ok(e, &format!("operandi.physics.simulate frame:{frame}"));
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
    let scene = e.evaluated(Purpose::Final);
    let world = scene.world_matrix(id).unwrap();
    (scene.item(id).unwrap().mesh.vertices.iter())
        .map(|p| world.transform_point3(*p))
        .collect()
}

/// How wide (along X) and how tall the points are.
fn size(points: &[DVec3]) -> (f64, f64) {
    let span = |f: fn(&DVec3) -> f64| {
        let (lo, hi) = points
            .iter()
            .map(f)
            .fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
        hi - lo
    };
    (span(|p| p.x), span(|p| p.y))
}

#[test]
fn a_jelly_block_lands_and_keeps_its_shape_where_sand_spreads() {
    let (mut jelly, a) = body("jelly");
    let start = size(&points_at(&mut jelly, a, 1));
    let landed = points_at(&mut jelly, a, 36);
    let (wide, tall) = size(&landed);
    let low = landed.iter().map(|p| p.y).fold(f64::MAX, f64::min);
    assert!(low < 0.1, "it fell to the floor: lowest point at {low}");
    assert!(
        (wide / start.0 - 1.0).abs() < 0.25 && (tall / start.1 - 1.0).abs() < 0.25,
        "jelly keeps its shape: {wide} x {tall} from {} x {}",
        start.0,
        start.1
    );
    let (mut sand, b) = body("sand");
    let (sand_wide, sand_tall) = size(&points_at(&mut sand, b, 36));
    assert!(
        sand_wide > 1.3 * start.0 && sand_tall < 0.8 * start.1,
        "sand spreads: {sand_wide} x {sand_tall}"
    );
}

#[test]
fn the_jelly_presets_fill_its_values_and_make_is_one_undo_step() {
    let (mut e, id) = body("sand");
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{id} type:jelly"),
    );
    let c = |e: &Editor| e.scene.item(id).unwrap().continuum().unwrap().clone();
    let own = c(&e).material_values();
    assert_eq!(c(&e).kind, ContinuumKind::Jelly);
    assert_eq!(
        (own.youngs_modulus, own.poisson_ratio, own.density),
        (5.0e4, 0.4, 1050.0),
        "jelly's own values are the solver's elastic material's"
    );
    for (preset, values) in [
        ("rubber", (1.0e6, 0.45, 1100.0)),
        ("foam", (2.0e4, 0.2, 100.0)),
        ("jelly", (5.0e4, 0.4, 1050.0)),
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.continuum.set item:{id} attr:preset value:{preset}"),
        );
        let v = c(&e).material_values();
        assert_eq!(
            (v.youngs_modulus, v.poisson_ratio, v.density),
            values,
            "{preset}"
        );
        assert_eq!(c(&e).kind, ContinuumKind::Jelly, "{preset}");
    }
    for _ in 0..3 {
        e.dispatch(Command::Undo).unwrap();
    }
    assert_eq!(c(&e).kind, ContinuumKind::Jelly, "each preset is one step");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(
        c(&e).kind,
        ContinuumKind::Sand,
        "making it jelly is one step"
    );
}

#[test]
fn jelly_saves_as_its_version_and_older_files_refuse_it() {
    let version = scene_features::version_of("jelly").expect("a feature");
    let (mut e, id) = body("sand");
    let sand = persistence::encode(&e.scene).unwrap();
    let doc: Value = serde_json::from_slice(&sand).unwrap();
    assert!(
        doc["version"].as_u64().unwrap() < u64::from(version),
        "a scene without jelly keeps the older version"
    );
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{id} type:jelly"),
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], version);
    let back = persistence::decode(&bytes).unwrap();
    let c = |scene: &Scene| scene.item(id).unwrap().continuum().cloned().unwrap();
    assert_eq!(c(&back), c(&e.scene));
    doc["version"] = (version - 1).into();
    let older = serde_json::to_vec(&doc).unwrap();
    let refused = persistence::decode(&older).unwrap_err();
    assert!(refused.contains(&version.to_string()), "{refused}");
}
