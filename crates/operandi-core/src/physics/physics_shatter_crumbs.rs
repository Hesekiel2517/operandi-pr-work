//! Crumbs (physics stage 8c): Shatter's `crumbs` adds a Particles item
//! fed by a Bond Breaks emitter, so every bond that cracks throws off that
//! many small grains with the piece that breaks away. With Secondary
//! Shatter the finest pieces crumble into grains as they come apart.
//!
//! The pieces themselves stay bodies: turning a piece wholly into grains
//! while the simulation runs needs bodies added and removed mid-run,
//! which isn't built yet. Operandi's own design, beyond Modo's Shatter;
//! sizes and defaults *provisional* (PHYS-Q18c).
use crate::physics_items::PhysicsData;
use crate::physics_particles::EmitterShape;
use crate::physics_shatter::{ShatterOptions, Shattered};
use crate::scene::Transform;
use crate::{Result, Scene};

/// A crumb's radius against the typical finest piece's size.
const CRUMB_SHARE: f64 = 0.12;
/// Crumb radii stay within these, metres.
const CRUMB_RADII: (f64, f64) = (0.002, 0.05);

/// Adds the crumbs' Particles item and its Bond Breaks emitter under
/// `group`.
pub(crate) fn add_crumbs(
    scene: &mut Scene,
    group: u64,
    name: &str,
    s: &Shattered,
    o: &ShatterOptions,
) -> Result<()> {
    let volume = s.pieces.iter().map(|p| p.volume).sum::<f64>() / s.pieces.len().max(1) as f64;
    let radius = (volume.cbrt() * CRUMB_SHARE).clamp(CRUMB_RADII.0, CRUMB_RADII.1);
    let system = scene.add_particles()?;
    let crumbs = scene.free_name(&format!("{name} Crumbs"));
    let item = scene.item_mut(system).expect("just added");
    item.name = crumbs;
    item.parent = Some(group);
    if let Some(PhysicsData::Particles(p)) = item.common.physics.as_deref_mut() {
        p.radius = radius;
        // As heavy as a grain of the pieces' material would be.
        let density = o.density.unwrap_or(1000.0);
        p.mass = density * 4.0 / 3.0 * std::f64::consts::PI * radius.powi(3);
        p.bounce = 0.1;
        p.friction = 0.8;
    }
    let emitter =
        scene.add_particle_emitter(EmitterShape::Breaks, Transform::default(), Some(system))?;
    let item = scene.item_mut(emitter).expect("just added");
    item.parent = Some(group);
    if let Some(PhysicsData::Emitter(e)) = item.common.physics.as_deref_mut() {
        e.rate = f64::from(o.crumbs);
        e.speed = 0.5;
    }
    Ok(())
}
