//! LXO import: a Modo soft body (`reType` softbody) as an Operandi Soft
//! Body (a cloth that keeps its shape, physics_cloth.rs).
//!
//! Modo's soft bodies are Bullet's: stiffnesses are shares from 0 (none)
//! to 1 (stiff), pressure inflates from 0 and Pose Match pulls back to the
//! start shape. Ours are compliances (how far an edge gives under a
//! newton) and a volume to keep. So every mapping here is a rough one,
//! counted in the report, and none of it was measured in Modo yet:
//! - Structure Stiffness → Stretch, Stiffness (bend) → Bend: compliance =
//!   base × (1 - k) / k, the base chosen so Modo's usual values land on
//!   Make Soft Body's (structure 0.8 → 0.001 m/N, bend 0.01 → 1);
//! - Pressure p → p + 1 times the start volume (0 stays no pressure);
//!   Volume Conservation alone keeps the start volume;
//! - Pose Match → Keep Shape; Drag → Drag; Linear Damping as Bullet's
//!   (dynamics_import.rs `damping`); bounce isn't a cloth setting;
//! - Density read per area with Modo's Density From Area, per volume
//!   otherwise, or the item's Local Mass spread over its area;
//! - Margin → Thickness, Self Collide, Do Collisions, Friction, Affected by
//!   Gravity; a Pin map named as ours (`Pin`) pins, any other is reported.
use super::phase1::{RawItem, number, text};
use crate::Scene;
use crate::physics_cloth::{ClothSettings, PIN_MAP};
use crate::physics_items::PhysicsData;
use glam::DVec3;

/// Compliance base for Structure Stiffness (m/N at k = 1/2).
const STRETCH_BASE: f64 = 0.004;
/// The same for bending.
const BEND_BASE: f64 = 0.0101;
/// The stiffest share below 1 read as a compliance (1 is no give).
const STIFFEST: f64 = 0.999;

fn compliance(k: f64, base: f64) -> f64 {
    if !k.is_finite() || k >= STIFFEST {
        return 0.0;
    }
    let k = k.max(1.0e-3);
    (base * (1.0 - k) / k).clamp(0.0, 1.0e3)
}

/// The mesh's surface area and enclosed volume, in its own space.
fn area_and_volume(scene: &Scene, id: u64) -> (f64, f64) {
    let Some(item) = scene.item(id) else {
        return (0.0, 0.0);
    };
    let mesh = &item.mesh;
    let (mut area, mut volume) = (0.0, 0.0);
    for f in mesh.faces.iter() {
        let p: Vec<DVec3> = (f.vertices.iter())
            .filter_map(|&i| mesh.vertices.get(i as usize).copied())
            .collect();
        for i in 1..p.len().saturating_sub(1) {
            area += 0.5 * (p[i] - p[0]).cross(p[i + 1] - p[0]).length();
            volume += p[0].dot(p[i].cross(p[i + 1])) / 6.0;
        }
    }
    (area, volume.abs())
}

/// kg per square metre from Modo's mass settings.
fn mass_per_area(raw: &RawItem, area: f64, volume: f64) -> Option<f64> {
    let per_area = match text(raw, "reMassSource") {
        Some("localMass") if area > 0.0 => number(raw, "reMass")? / area,
        _ => {
            let d = number(raw, "reDensity")?;
            if text(raw, "reDensityFrom") == Some("densityFromArea") || area <= 0.0 {
                d
            } else {
                d * volume / area
            }
        }
    };
    (per_area.is_finite() && per_area > 0.0).then(|| per_area.clamp(1.0e-6, 1.0e4))
}

/// Makes Modo soft body `raw` (imported as item `id`) a Soft Body; false
/// when the item can't be one. `rough` counts what is only roughly
/// matched, `out` what is left out.
pub(super) fn apply(
    scene: &mut Scene,
    raw: &RawItem,
    id: u64,
    mut rough: impl FnMut(&str),
    mut out: impl FnMut(&str),
) -> bool {
    if !scene
        .item(id)
        .is_some_and(|i| i.is_mesh() && !i.mesh.faces.is_empty())
    {
        return false;
    }
    let (area, volume) = area_and_volume(scene, id);
    let mut c = ClothSettings::soft_body();
    if let Some(m) = mass_per_area(raw, area, volume) {
        c.mass_per_area = m;
    }
    if let Some(k) = number(raw, "reStructStiffness") {
        c.stretch = compliance(k, STRETCH_BASE);
    }
    if let Some(k) = number(raw, "reStiffness") {
        c.bend = compliance(k, BEND_BASE);
    }
    let pressure = number(raw, "rePressure").unwrap_or(0.0);
    if pressure != 0.0 {
        c.pressure = (1.0 + pressure).clamp(0.05, 100.0);
    } else if number(raw, "reVolumeConservation").unwrap_or(0.0) > 0.0 {
        c.pressure = 1.0;
    }
    if let Some(s) = number(raw, "rePoseMatch") {
        c.shape = s.clamp(0.0, 1.0);
    }
    if let Some(d) = number(raw, "reDrag").filter(|d| d.is_finite() && *d >= 0.0) {
        c.drag = d.min(1.0e4);
    }
    if let Some(d) = number(raw, "reLinearDamping").filter(|d| *d > 0.0 && *d < 1.0) {
        c.damping = (-(1.0 - d).ln()).min(1.0e3);
    }
    if let Some(f) = number(raw, "reFriction").filter(|f| f.is_finite() && *f >= 0.0) {
        c.friction = f.min(1.0e3);
    }
    if let Some(m) = number(raw, "reMargin").filter(|m| m.is_finite() && *m > 0.0) {
        c.thickness = m.min(10.0);
    }
    c.self_collide = number(raw, "reSelfCollide").is_some_and(|v| v != 0.0);
    c.collide = number(raw, "reDoCollisions") != Some(0.0);
    if number(raw, "reUseGravity") == Some(0.0) {
        c.gravity_scale = 0.0;
    }
    if text(raw, "rePinMap").is_some_and(|m| !m.is_empty() && m != PIN_MAP) {
        out("soft-body pin maps not named Pin");
    }
    if text(raw, "reGoalMap").is_some_and(|m| !m.is_empty()) {
        out("soft-body goal maps");
    }
    rough("soft bodies (Bullet's stiffness and pressure read as ours, not measured)");
    let item = scene.item_mut(id).expect("checked above");
    item.common.physics = Some(Box::new(PhysicsData::Cloth(c)));
    true
}
