//! The sand, snow, soil and liquid UI in the real app
//! (physics_continua_ui.rs, physics stages 8 and 10): Make Sand gives a
//! mesh its Material Body tab, its rows and buttons map to the commands,
//! the tab draws for every type, and the simulated grains show in the
//! drawn scene. Core behaviour is in operandi-core/tests/physics_continua.rs.
use crate::tests::draw;
use crate::*;
use operandi_core::physics_continua::ContinuumKind;

const SIZE: Vec2 = vec2(1440., 900.);

/// A 0.4 m block at y = 1 made sand, in a small domain.
fn app_with_sand() -> (Operandi, Context, u64) {
    let mut a = Operandi::empty();
    let ctx = Context::default();
    theme::install(&ctx);
    draw(&mut a, &ctx, SIZE, vec![]);
    a.run(Command::NewMesh);
    let block = a.editor.scene.active().unwrap().id;
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::new(0., 1., 0.), DVec3::splat(0.4))
            .unwrap()
            .into();
    a.run_command_line("operandi.physics.continuum.make type:sand");
    a.run_command_line("operandi.physics.continuum.set attr:domainMargin value:0.3");
    (a, ctx, block)
}

#[test]
fn make_sand_gives_the_mesh_its_material_tab() {
    let (mut a, ctx, block) = app_with_sand();
    assert!(a.editor.scene.item(block).unwrap().is_continuum());
    assert!(
        a.property_tabs()
            .contains(&physics_continua_ui::MATERIAL_TAB)
    );
    assert!(!a.property_tabs().contains(&physics_cloth_ui::CLOTH_TAB));
    for label in ["Resolution", "Friction Angle", "Splashiness", "Margin"] {
        assert_eq!(
            physics_ui::control_command(physics_continua_ui::MATERIAL_TAB, label),
            Some("operandi.physics.continuum.set")
        );
    }
    assert_eq!(
        physics_ui::control_command(physics_continua_ui::MATERIAL_TAB, "Remove Material"),
        Some("operandi.physics.continuum.remove")
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    a.run(Command::Undo);
    a.run(Command::Undo);
    assert!(!a.editor.scene.item(block).unwrap().is_continuum());
    assert!(
        !a.property_tabs()
            .contains(&physics_continua_ui::MATERIAL_TAB)
    );
}

#[test]
fn the_tab_draws_for_every_type() {
    let (mut a, ctx, block) = app_with_sand();
    for kind in ContinuumKind::ALL {
        a.run_command_line(&format!(
            "operandi.physics.continuum.set attr:type value:{}",
            kind.word()
        ));
        assert_eq!(
            a.editor
                .scene
                .item(block)
                .unwrap()
                .continuum()
                .unwrap()
                .kind,
            kind
        );
        let _ = Context::default().run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| a.physics_continuum_tab(ui));
        });
        draw(&mut a, &ctx, SIZE, vec![]);
    }
}

#[test]
fn simulated_sand_shows_as_points_in_the_drawn_scene() {
    let (mut a, ctx, block) = app_with_sand();
    let before = a.editor.scene.item(block).unwrap().mesh.vertices.clone();
    a.run_command_line("operandi.physics.simulate frame:12");
    a.run_command_line("operandi.time.set frame:12");
    draw(&mut a, &ctx, SIZE, vec![]);
    let shown = a
        .editor
        .evaluated(operandi_core::evaluate::Purpose::Final)
        .item(block)
        .unwrap()
        .mesh
        .clone();
    assert!(shown.vertices.len() > 300, "{}", shown.vertices.len());
    assert_eq!(shown.faces.len(), 0);
    assert_eq!(a.editor.scene.item(block).unwrap().mesh.vertices, before);
}
