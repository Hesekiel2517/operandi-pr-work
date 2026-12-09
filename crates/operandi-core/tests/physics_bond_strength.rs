//! Bond strength by falloff (physics stage 8c):
//! `operandi.physics.constraint.strength` scales the selected bonds'
//! break limits by `factor`, weighted by the active falloff at each
//! bond. No falloff scales every bond; a Radial falloff only those inside
//! it; selecting the shattered group picks every bond under it; bad
//! factors, point-based falloffs and no bonds are refused; one undo step.
//! The name is provisional (PHYS-Q18).
use glam::DVec3;
use operandi_core::physics_items::PhysicsData;
use operandi_core::*;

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

/// A 2 m block shattered into 12 pieces (Break Force 500), the group
/// selected.
fn shattered() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = "Block".into();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(2.0))
        .unwrap()
        .into();
    ok(
        &mut e,
        "operandi.physics.shatter pieces:12 seed:4 breakForce:500",
    );
    e
}

/// Every bond's position and Break Force.
fn bonds(e: &Editor) -> Vec<(DVec3, f64)> {
    e.scene
        .items
        .iter()
        .filter_map(|i| match i.common.physics.as_deref() {
            Some(PhysicsData::Constraint(c)) => Some((
                e.scene
                    .world_matrix(i.id)
                    .unwrap()
                    .transform_point3(DVec3::ZERO),
                c.break_force?,
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn no_falloff_scales_every_bond_of_the_group() {
    let mut e = shattered();
    let before = bonds(&e);
    assert!(before.len() > 5, "{}", before.len());
    ok(&mut e, "operandi.physics.constraint.strength factor:0.5");
    for (b, a) in bonds(&e).iter().zip(&before) {
        assert!((b.1 - a.1 * 0.5).abs() < 1e-9, "{b:?} from {a:?}");
    }
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(bonds(&e), before, "one undo step");
    e.dispatch(Command::Redo).unwrap();
    assert!((bonds(&e)[0].1 - before[0].1 * 0.5).abs() < 1e-9);
}

#[test]
fn a_radial_falloff_weakens_only_the_bonds_inside_it() {
    let mut e = shattered();
    let before = bonds(&e);
    let corner = DVec3::splat(1.0);
    e.spatial_falloff = Some(Falloff::Radial(RadialFalloff {
        center: corner,
        size: DVec3::splat(1.2),
        world: true,
        ..RadialFalloff::default()
    }));
    ok(&mut e, "operandi.physics.constraint.strength factor:0.1");
    let after = bonds(&e);
    let (mut weaker, mut same) = (0, 0);
    for ((at, f), (_, was)) in after.iter().zip(&before) {
        let w = (1.0 - ((*at - corner) / 1.2).length()).clamp(0.0, 1.0);
        let want = was * (1.0 + (0.1 - 1.0) * w);
        assert!((f - want).abs() < 1e-6, "{at}: {f} not {want}");
        if w > 0.0 {
            weaker += 1;
        } else {
            same += 1;
        }
    }
    assert!(weaker > 0 && same > 0, "{weaker} weaker, {same} untouched");
}

#[test]
fn selecting_one_piece_picks_its_bonds() {
    let mut e = shattered();
    let piece = e
        .scene
        .items
        .iter()
        .find(|i| i.is_mesh() && i.physics_body().is_some())
        .unwrap()
        .id;
    let before = bonds(&e);
    ok(
        &mut e,
        &format!("operandi.physics.constraint.strength item:{piece} factor:3"),
    );
    let changed = bonds(&e)
        .iter()
        .zip(&before)
        .filter(|(a, b)| a.1 != b.1)
        .count();
    assert!(changed > 0 && changed < before.len(), "{changed}");
}

#[test]
fn bad_input_is_refused_and_changes_nothing() {
    let mut e = shattered();
    let before = bonds(&e);
    for bad in ["factor:0", "factor:-2", "factor:5000", "factor:soft", ""] {
        err(
            &mut e,
            &format!("operandi.physics.constraint.strength {bad}"),
        );
    }
    e.spatial_falloff = Some(Falloff::Selection(SelectionFalloff::default()));
    assert!(err(&mut e, "operandi.physics.constraint.strength factor:2").contains("Radial"));
    e.spatial_falloff = None;
    e.scene.select_item(None);
    assert!(err(&mut e, "operandi.physics.constraint.strength factor:2").contains("Select"));
    assert_eq!(bonds(&e), before);
}
