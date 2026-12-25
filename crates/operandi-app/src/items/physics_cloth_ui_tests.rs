//! The cloth UI in the real app (physics_cloth_ui.rs, physics stage 6):
//! Make Cloth gives a mesh its Cloth tab, its rows and buttons map to the
//! cloth commands, and the simulated shape shows in the drawn scene.
//! Core behaviour is in operandi-core/tests/physics_cloth.rs.
use crate::tests::draw;
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

/// A flat 1 m sheet of 5 × 5 points at y = 1, made cloth.
fn app_with_cloth() -> (Operandi, Context, u64) {
    let mut a = Operandi::empty();
    let ctx = Context::default();
    theme::install(&ctx);
    draw(&mut a, &ctx, SIZE, vec![]);
    a.run(Command::NewMesh);
    let sheet = a.editor.scene.active().unwrap().id;
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::new(0., 1., 0.), DVec3::new(1., 0.02, 1.))
            .unwrap()
            .into();
    a.run_command_line("operandi.physics.cloth.make");
    (a, ctx, sheet)
}

#[test]
fn make_cloth_gives_the_mesh_its_cloth_tab() {
    let (mut a, ctx, sheet) = app_with_cloth();
    assert!(a.editor.scene.item(sheet).unwrap().is_cloth());
    assert!(a.property_tabs().contains(&physics_cloth_ui::CLOTH_TAB));
    assert!(!a.property_tabs().contains(&physics_ui::PHYSICS_TAB));
    for label in [
        "Stretch",
        "Pressure",
        "Keep Shape",
        "Mass per Length",
        "Thickness",
    ] {
        assert_eq!(
            physics_ui::control_command(physics_cloth_ui::CLOTH_TAB, label),
            Some("operandi.physics.cloth.set")
        );
    }
    assert_eq!(
        physics_ui::control_command(physics_cloth_ui::CLOTH_TAB, "Freeze Simulation"),
        Some("operandi.physics.cloth.freeze")
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    a.run(Command::Undo);
    assert!(!a.editor.scene.item(sheet).unwrap().is_cloth());
    assert!(!a.property_tabs().contains(&physics_cloth_ui::CLOTH_TAB));
}

#[test]
fn simulated_cloth_shows_in_the_drawn_scene() {
    let (mut a, ctx, sheet) = app_with_cloth();
    let before = a.editor.scene.item(sheet).unwrap().mesh.vertices.clone();
    a.run_command_line("operandi.physics.simulate frame:12");
    a.run_command_line("operandi.time.set frame:12");
    draw(&mut a, &ctx, SIZE, vec![]);
    let shown = a
        .editor
        .evaluated(operandi_core::evaluate::Purpose::Final)
        .item(sheet)
        .unwrap()
        .mesh
        .vertices
        .clone();
    assert_eq!(shown.len(), before.len());
    assert!(shown[0].y < before[0].y - 0.1, "it fell: {:?}", shown[0]);
    assert_eq!(a.editor.scene.item(sheet).unwrap().mesh.vertices, before);
}

/// The Solid rows map to the cloth command, and a solid cloth shows its
/// own mesh points, not the interior ones the solver adds.
#[test]
fn a_solid_cloth_draws_its_own_points() {
    for label in [
        "Solid",
        "Tetrahedron Size",
        "Density",
        "Stiffness",
        "Poisson's Ratio",
    ] {
        assert_eq!(
            physics_ui::control_command(physics_cloth_ui::CLOTH_TAB, label),
            Some("operandi.physics.cloth.set"),
            "{label}"
        );
    }
    let mut a = Operandi::empty();
    let ctx = Context::default();
    theme::install(&ctx);
    draw(&mut a, &ctx, SIZE, vec![]);
    a.run(Command::NewMesh);
    let id = a.editor.scene.active().unwrap().id;
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::new(0., 1., 0.), DVec3::splat(0.3))
            .unwrap()
            .into();
    a.run_command_line("operandi.physics.cloth.make");
    a.run_command_line("operandi.physics.cloth.set attr:solid value:true");
    a.run_command_line("operandi.physics.cloth.set attr:tetSize value:0.1");
    assert!(a.editor.scene.item(id).unwrap().cloth().unwrap().solid.on);
    draw(&mut a, &ctx, SIZE, vec![]);
    let before = a.editor.scene.item(id).unwrap().mesh.vertices.clone();
    a.run_command_line("operandi.physics.simulate frame:12");
    a.run_command_line("operandi.time.set frame:12");
    draw(&mut a, &ctx, SIZE, vec![]);
    let final_scene = a.editor.evaluated(operandi_core::evaluate::Purpose::Final);
    let shown = &final_scene.item(id).unwrap().mesh.vertices;
    assert_eq!(shown.len(), before.len());
    assert!(shown[0].y < before[0].y - 0.1, "it fell: {:?}", shown[0]);
}
