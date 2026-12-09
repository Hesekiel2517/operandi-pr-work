//! Bonds in the viewport (#865, bond view): once a dropped shattered block
//! lands, its broken bonds are left out of the drawing, the bonds still
//! holding are drawn on their pieces (the solver moves the joint along), and
//! the bond view colours bonds of different strength.
use crate::camera_light_ui::Mark;
use crate::tests::draw;
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

/// A 1 m block dropped from 3 m onto a floor, shattered with weak glue,
/// simulated and shown at frame 40.
fn landed() -> Operandi {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let floor = a.editor.scene.active().unwrap().id;
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::new(20., 1., 20.))
            .unwrap()
            .into();
    a.editor.scene.active_mut().unwrap().transform.translation = DVec3::new(0., -0.5, 0.);
    a.run_command_line(&format!("operandi.physics.makeCollider item:{floor}"));
    a.run(Command::NewMesh);
    let block = a.editor.scene.active_mut().unwrap();
    block.mesh = operandi_core::cube_geometry(DVec3::ZERO, DVec3::ONE)
        .unwrap()
        .into();
    block.transform.translation = DVec3::new(0., 3., 0.);
    block.transform.rotation = DVec3::new(0.4, 0., 0.5);
    let block = block.id;
    a.run_command_line(&format!(
        "operandi.physics.shatter item:{block} pieces:10 seed:2 breakForce:200"
    ));
    a.run_command_line("operandi.physics.simulate frame:40");
    a.run_command_line("operandi.time.set frame:40");
    let ctx = Context::default();
    theme::install(&ctx);
    draw(&mut a, &ctx, SIZE, vec![]);
    a
}

fn bond_ids(a: &Operandi) -> Vec<u64> {
    a.editor.scene.physics_constraints().map(|i| i.id).collect()
}

#[test]
fn broken_bonds_are_found_and_bonds_ride_on_their_pieces() {
    let a = landed();
    let shades = crate::physics_constraint_ui::BondShades::new(&a.editor);
    let ids = bond_ids(&a);
    let broken: Vec<u64> = ids
        .iter()
        .copied()
        .filter(|&id| shades.is_broken(id))
        .collect();
    assert!(!broken.is_empty(), "the landing broke bonds");
    let r = Rect::from_min_size(Pos2::ZERO, SIZE);
    let scene = &a.editor.scene;
    for id in ids {
        let item = scene.item(id).unwrap();
        let c = item.physics_constraint().unwrap();
        let body = scene
            .world_matrix(c.body_a.unwrap())
            .unwrap()
            .transform_point3(DVec3::ZERO);
        let marks = a.physics_constraint_marks(item, r, 1.0).unwrap();
        // The cross's middle is where the joint is now.
        let at = marks
            .iter()
            .find_map(|m| match m {
                Mark::Dotted([at, _]) => Some(*at),
                _ => None,
            })
            .unwrap();
        assert!(
            at.distance(body) < 1.0,
            "bond {id} drawn {} m from its piece",
            at.distance(body)
        );
    }
}

#[test]
fn bonds_of_different_strength_get_different_colours() {
    let mut a = landed();
    a.run_command_line("operandi.time.set frame:0");
    let ids = bond_ids(&a);
    let shades = crate::physics_constraint_ui::BondShades::new(&a.editor);
    let scene = &a.editor.scene;
    assert!(
        ids.iter()
            .all(|&id| shades.color(scene.item(id).unwrap()).is_none()),
        "equal bonds keep the usual colour"
    );
    a.editor.scene.select_item(Some(ids[0]));
    a.run_command_line("operandi.physics.constraint.strength factor:0.1");
    let shades = crate::physics_constraint_ui::BondShades::new(&a.editor);
    let scene = &a.editor.scene;
    let weak = shades.color(scene.item(ids[0]).unwrap()).unwrap();
    let strong = shades.color(scene.item(ids[1]).unwrap()).unwrap();
    assert!(
        weak.r() > weak.b() && strong.b() > strong.r(),
        "{weak:?} {strong:?}"
    );
}
