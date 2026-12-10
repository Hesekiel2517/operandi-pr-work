//! The Particle Surface UI in the real app (physics_surface_ui.rs,
//! physics stage 11): Add Particle Surface gives a new item its Particle
//! Surface tab, its rows and buttons map to the commands, the tab draws,
//! and the surface shows in the drawn scene around simulated liquid. Core
//! behaviour is in operandi-core/tests/physics_surface.rs.
use crate::tests::draw;
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

/// A 0.4 m block at y = 1 made liquid, in a small domain, with a surface.
fn app_with_surface() -> (Operandi, Context, u64, u64) {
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
    a.run_command_line("operandi.physics.continuum.make type:liquid");
    a.run_command_line(
        "operandi.physics.continuum.set attr:domain value:[-0.6,0,-0.6,0.6,1.4,0.6]",
    );
    a.run_command_line("operandi.physics.surface.add");
    let surface = a.editor.scene.active().unwrap().id;
    (a, ctx, block, surface)
}

#[test]
fn add_particle_surface_gives_the_new_item_its_tab() {
    let (mut a, ctx, block, surface) = app_with_surface();
    assert_ne!(block, surface);
    assert!(a.editor.scene.item(surface).unwrap().is_particle_surface());
    assert!(
        a.property_tabs()
            .contains(&crate::items::physics_surface_ui::SURFACE_TAB)
    );
    for label in [
        "Particle Radius",
        "Voxel Size",
        "Reach",
        "Smoothing",
        "Source",
    ] {
        assert_eq!(
            physics_ui::control_command(crate::items::physics_surface_ui::SURFACE_TAB, label),
            Some("operandi.physics.surface.set")
        );
    }
    assert_eq!(
        physics_ui::control_command(
            crate::items::physics_surface_ui::SURFACE_TAB,
            "Freeze Surface"
        ),
        Some("operandi.physics.surface.freeze")
    );
    assert_eq!(
        physics_ui::control_command(physics_continua_ui::MATERIAL_TAB, "Add Particle Surface"),
        Some("operandi.physics.surface.add")
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    let _ = Context::default().run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| a.particle_surface_tab(ui));
    });
    a.run(Command::Undo);
    assert!(a.editor.scene.item(surface).is_none());
    assert!(
        !a.property_tabs()
            .contains(&crate::items::physics_surface_ui::SURFACE_TAB)
    );
}

#[test]
fn the_surface_shows_around_simulated_liquid_in_the_drawn_scene() {
    let (mut a, ctx, _, surface) = app_with_surface();
    a.run_command_line("operandi.physics.simulate frame:12");
    a.run_command_line("operandi.time.set frame:12");
    draw(&mut a, &ctx, SIZE, vec![]);
    let shown = a
        .editor
        .evaluated(operandi_core::evaluate::Purpose::Final)
        .item(surface)
        .unwrap()
        .mesh
        .clone();
    assert!(shown.faces.len() > 100, "{}", shown.faces.len());
    assert!(a.editor.scene.item(surface).unwrap().mesh.faces.is_empty());
}
