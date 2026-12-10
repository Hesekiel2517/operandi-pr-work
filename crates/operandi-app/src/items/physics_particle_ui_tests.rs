//! The particle UI in the real app (physics_particle_ui.rs, physics stage
//! 4): Animate > Dynamics adds particles, the Particles and Particle
//! Emitter tabs, the emitter's glyph for every type, and simulated
//! particles drawn and replicated. Core behaviour is in
//! operandi-core/tests/physics_particles.rs.
use crate::tests::draw;
use crate::*;
use operandi_core::physics_particles::EmitterShape;

const SIZE: Vec2 = vec2(1440., 900.);

fn app() -> (Operandi, Context) {
    let mut a = Operandi::empty();
    let ctx = Context::default();
    theme::install(&ctx);
    draw(&mut a, &ctx, SIZE, vec![]);
    (a, ctx)
}

/// Add Particles makes a Particles item (its own tab) and an emitter (its
/// own tab, a glyph for every type); a second emitter comes from Add
/// Emitter; each step undoes in one go.
#[test]
fn particles_and_emitters_have_their_tabs_and_glyphs() {
    let (mut a, ctx) = app();
    a.run_command_line("operandi.physics.particles.add type:disc position:[0,2,0]");
    let system = a.editor.scene.active().unwrap().id;
    assert!(a.editor.scene.item(system).unwrap().is_particles());
    assert_eq!(a.property_tabs()[0], physics_particle_ui::PARTICLES_TAB);
    let emitter = a.editor.scene.particle_emitters().next().unwrap().id;
    a.editor.scene.select_item(Some(emitter));
    assert_eq!(a.property_tabs()[0], physics_particle_ui::EMITTER_TAB);
    draw(&mut a, &ctx, SIZE, vec![]);
    let r = Rect::from_min_size(Pos2::ZERO, SIZE);
    for shape in EmitterShape::ALL {
        if shape == EmitterShape::Surface {
            continue;
        }
        a.run_command_line(&format!(
            "operandi.physics.emitter.set attr:type value:{}",
            shape.word()
        ));
        let item = a.editor.scene.item(emitter).unwrap().clone();
        let marks = a.particle_emitter_marks(&item, r, 1.0).unwrap();
        assert!(!marks.is_empty(), "{shape:?} draws something");
    }
    a.run(Command::Undo);
    let shape = |a: &Operandi| {
        a.editor
            .scene
            .item(emitter)
            .unwrap()
            .particle_emitter()
            .unwrap()
            .shape
    };
    assert_eq!(shape(&a), EmitterShape::Deaths, "the step before Breaks");
    a.editor.scene.select_item(Some(system));
    a.run_command_line("operandi.physics.emitter.add type:sphere");
    assert_eq!(a.editor.scene.particle_emitters().count(), 2);
    a.run(Command::Undo);
    assert_eq!(a.editor.scene.particle_emitters().count(), 1);
}

/// Simulated particles show at the current frame and draw without
/// trouble; Replicate on Particles puts a copy of the selected mesh on
/// every particle.
#[test]
fn particles_simulate_draw_and_replicate() {
    let (mut a, ctx) = app();
    a.run_command_line("operandi.physics.particles.add position:[0,3,0]");
    let system = a.editor.scene.active().unwrap().id;
    a.run(Command::NewMesh);
    let rock = a.editor.scene.active().unwrap().id;
    a.editor.scene.active_mut().unwrap().mesh =
        operandi_core::cube_geometry(DVec3::ZERO, DVec3::splat(0.1))
            .unwrap()
            .into();
    a.run_command_line("operandi.physics.simulate frame:24");
    a.run_command_line("operandi.time.set frame:24");
    draw(&mut a, &ctx, SIZE, vec![]);
    let shown = a
        .editor
        .scene
        .particle_points
        .get(system)
        .map_or(0, |p| p.data.len());
    assert!(shown > 20, "{shown} particles shown");
    a.editor.scene.select_item(Some(system));
    a.editor.scene.toggle_item(rock);
    a.run_command_line("operandi.physics.particles.replicate");
    let rep = a.editor.scene.active().unwrap().id;
    assert_eq!(
        a.editor
            .scene
            .item(rep)
            .unwrap()
            .replicator
            .as_deref()
            .unwrap()
            .point_source,
        system
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    let copies = a
        .editor
        .evaluated(operandi_core::evaluate::Purpose::Final)
        .items
        .iter()
        .filter(|i| i.instance_of == Some(rock))
        .count();
    assert_eq!(copies, shown);
}

#[test]
fn particles_draw_as_lit_balls() {
    let ball = crate::physics_particle_ui::Ball::new(egui::Color32::from_rgb(100, 150, 200));
    assert_eq!(ball.body, egui::Color32::from_rgb(100, 150, 200));
    for (rim, body, light) in [
        (ball.rim.r(), 100, ball.light.r()),
        (ball.rim.g(), 150, ball.light.g()),
        (ball.rim.b(), 200, ball.light.b()),
    ] {
        assert!(rim < body && body < light, "dark rim, lit highlight");
    }
}

/// Far particles stay lit balls: even the smallest ball is shaded, not a
/// flat dot (Leo, 2026-12-10).
#[test]
fn far_particles_stay_lit_balls() {
    use crate::physics_particle_ui::{Ball, MIN_BALL};
    assert!(Ball::shaded(MIN_BALL));
    assert!(Ball::shaded(2.0), "2 points was flat before");
}
