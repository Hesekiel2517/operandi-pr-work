//! Sand, snow, soil and liquids in the app (physics stages 8 and 10, app
//! side): the Material tab of a material body. The simulated grains show
//! through the evaluated scene as points, like a Particles item's, so
//! there is nothing extra to draw.
//!
//! Every edit goes through `Command::Physics(PhysicsCommand::Continuum)`,
//! the same operations `operandi.physics.continuum.*` run (UIC-225).
//! Labels and defaults are provisional (PHYS-Q20).
use crate::unavailable::Gate;
use crate::*;
use operandi_core::physics_commands::PhysicsCommand;
use operandi_core::physics_continua::{
    ContinuumEdit, ContinuumKind, ContinuumSettings, MAX_NARROW_BAND, MAX_SURFACE_TENSION,
};
use operandi_core::physics_continua_commands::ContinuumCommand;

/// The Properties tab of a sand, snow, soil or liquid mesh.
pub(crate) const MATERIAL_TAB: &str = "Material Body";

const COLLIDE_OFF: &str = "Switch Collide on first";
const NOT_SAND: &str = "Only sand and soil pile at an angle";
const NOT_SOIL: &str = "Only soil holds together";
const NOT_SOLID: &str = "Liquids have no stiffness";
const NOT_SLURRY: &str = "Only slurry has a viscosity here";
const NOT_LIQUID: &str = "Only Liquid (FLIP) has these";
const KEEPS_SWIRLS: &str = "Switch Keep Swirls off first";

impl Operandi {
    /// The Material Body tab (UIC-100..124 rows).
    pub(crate) fn physics_continuum_tab(&mut self, ui: &mut Ui) {
        let Some(item) = self.editor.scene.active().cloned() else {
            return;
        };
        let Some(old) = item.continuum().cloned() else {
            return;
        };
        let solvers: Vec<(Option<u64>, String)> = std::iter::once((None, "First Solver".into()))
            .chain(
                self.editor
                    .scene
                    .dynamics_solvers()
                    .map(|s| (Some(s.id), s.name.clone())),
            )
            .collect();
        let bounds = world_bounds(&self.editor.scene, &item);
        let mut next = old.clone();
        crate::form::rows::section(ui, "Material", false, |ui| {
            material_rows(ui, item.id, &mut next, &solvers);
        });
        crate::form::rows::section(ui, "Domain", false, |ui| {
            domain_rows(ui, &mut next, bounds);
        });
        crate::form::rows::section(ui, "Behaviour", false, |ui| {
            behaviour_rows(ui, &mut next);
        });
        self.add_particle_surface_button(ui);
        if crate::option_row::button(ui, "Remove Material")
            .on_hover_text("Take the sand, snow, soil or liquid off this mesh")
            .clicked()
        {
            self.run(Command::Physics(PhysicsCommand::Continuum(
                ContinuumCommand::Remove {
                    items: self.editor.scene.picked_items(),
                },
            )));
            return;
        }
        if let Some(edit) = continuum_change(&old, &next) {
            self.run(Command::Physics(PhysicsCommand::Continuum(
                ContinuumCommand::Edit {
                    items: self.editor.scene.picked_items(),
                    edit,
                },
            )));
        }
        let name = format!("{}:", item.name);
        let solvers: Vec<u64> = self.editor.scene.dynamics_solvers().map(|s| s.id).collect();
        for solver in solvers {
            for problem in self.editor.physics_problems(solver) {
                if problem.starts_with(&name) {
                    ui.colored_label(ui.visuals().error_fg_color, problem);
                }
            }
        }
    }
}

/// The mesh's world bounds, for the automatic domain shown in the rows.
fn world_bounds(scene: &operandi_core::Scene, item: &operandi_core::Item) -> (DVec3, DVec3) {
    let Ok(world) = scene.world_matrix(item.id) else {
        return (DVec3::ZERO, DVec3::ZERO);
    };
    item.mesh
        .vertices
        .iter()
        .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
            let w = world.transform_point3(*p);
            (lo.min(w), hi.max(w))
        })
}

fn number(ui: &mut Ui, label: &str, value: &mut f64, speed: f64, range: (f64, f64), unit: &str) {
    crate::option_row::field_row(ui, label, |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(value)
                .speed(speed)
                .range(range.0..=range.1)
                .max_decimals(4)
                .suffix(unit),
        );
    });
}

fn distance(ui: &mut Ui, label: &str, value: &mut f64, range: (f64, f64), tip: &str) {
    crate::option_row::field_row(ui, label, |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(value)
                .speed(0.001)
                .range(range.0..=range.1)
                .distance(),
        )
        .on_hover_text(tip);
    });
}

/// Enable, Solver, Type, Resolution, Start Velocity, Gravity Scale.
fn material_rows(
    ui: &mut Ui,
    id: u64,
    next: &mut ContinuumSettings,
    solvers: &[(Option<u64>, String)],
) {
    crate::option_row::check(ui, "Enable", &mut next.enabled)
        .on_hover_text("Off leaves the mesh as it is without simulating it");
    let choices: Vec<(Option<u64>, &str)> = solvers.iter().map(|(i, n)| (*i, n.as_str())).collect();
    crate::option_row::choice(
        ui,
        &format!("continuum-solver-{id}"),
        "Solver",
        &mut next.solver,
        &choices,
    )
    .response
    .on_hover_text("The Dynamics Solver that simulates this material");
    let kinds: Vec<(ContinuumKind, &str)> =
        ContinuumKind::ALL.iter().map(|k| (*k, k.label())).collect();
    crate::option_row::choice(
        ui,
        &format!("continuum-kind-{id}"),
        "Type",
        &mut next.kind,
        &kinds,
    )
    .response
    .on_hover_text(
        "Sand, Snow, Soil and Slurry run on the material-point solver; Liquid on the FLIP solver",
    );
    distance(
        ui,
        "Resolution",
        &mut next.resolution,
        (0.001, 10.0),
        "Distance between grains (Liquid: voxel size). Half the size is eight times the points and much slower",
    );
    crate::option_row::vector(
        ui,
        "Start Velocity",
        &["X", "Y", "Z"],
        "m/s the material starts with, world space",
        |ui, k| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut next.velocity[k])
                    .speed(0.01)
                    .max_decimals(3)
                    .suffix(" m/s"),
            );
        },
    );
    number(
        ui,
        "Gravity Scale",
        &mut next.gravity_scale,
        0.01,
        (-1.0e3, 1.0e3),
        "",
    );
}

/// Automatic, Margin, or the box's corners.
fn domain_rows(ui: &mut Ui, next: &mut ContinuumSettings, bounds: (DVec3, DVec3)) {
    let mut auto = next.domain_min.is_none();
    crate::option_row::check(ui, "Automatic", &mut auto)
        .on_hover_text("The box the material moves in: the mesh's bounds grown by Margin");
    if !auto && next.domain_min.is_none() {
        // Switched off: start from the box it had.
        let (lo, hi) = next.domain(bounds.0, bounds.1);
        next.domain_min = Some(lo);
        next.domain_max = Some(hi);
    } else if auto {
        next.domain_min = None;
        next.domain_max = None;
    }
    if auto {
        distance(
            ui,
            "Margin",
            &mut next.domain_margin,
            (0.0, 1.0e3),
            "How far the box reaches past the mesh on every side; its sides are walls",
        );
        return;
    }
    for (label, corner) in [("Min", &mut next.domain_min), ("Max", &mut next.domain_max)] {
        let Some(v) = corner.as_mut() else {
            continue;
        };
        crate::option_row::vector(ui, label, &["X", "Y", "Z"], "", |ui, k| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut v[k])
                    .speed(0.01)
                    .distance(),
            );
        });
    }
}

/// Collide, Friction, Friction Angle, Cohesion, Stiffness, Density,
/// Viscosity and the liquid's rows, each greyed where the type doesn't use
/// it.
fn behaviour_rows(ui: &mut Ui, next: &mut ContinuumSettings) {
    let kind = next.kind;
    let flip = kind.is_flip();
    let mpm = !flip;
    crate::option_row::check(ui, "Collide", &mut next.collide)
        .on_hover_text("Bodies push the material aside (one way: it doesn't push them)");
    ui.gated_ui(
        (!next.collide || flip).then_some(if flip { NOT_LIQUID } else { COLLIDE_OFF }),
        |ui| {
            number(ui, "Friction", &mut next.friction, 0.01, (0.0, 10.0), "");
        },
    );
    let piles = matches!(kind, ContinuumKind::Sand | ContinuumKind::Soil);
    ui.gated_ui((!piles).then_some(NOT_SAND), |ui| {
        number(
            ui,
            "Friction Angle",
            &mut next.friction_angle,
            0.5,
            (0.0, 89.0),
            "°",
        );
    });
    ui.gated_ui((kind != ContinuumKind::Soil).then_some(NOT_SOIL), |ui| {
        number(
            ui,
            "Cohesion",
            &mut next.cohesion,
            10.0,
            (0.0, 1.0e8),
            " Pa",
        );
    });
    let solid = mpm && kind != ContinuumKind::Slurry;
    ui.gated_ui((!solid).then_some(NOT_SOLID), |ui| {
        crate::option_row::field_row(ui, "Stiffness", |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut next.stiffness)
                    .speed(1000.0)
                    .range(0.0..=1.0e10)
                    .suffix(" Pa"),
            )
            .on_hover_text("Young's modulus; 0 is the material's own");
        });
    });
    ui.gated_ui(flip.then_some(NOT_LIQUID), |ui| {
        crate::option_row::field_row(ui, "Density", |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut next.density)
                    .speed(1.0)
                    .range(0.0..=1.0e5)
                    .suffix(" kg/m³"),
            )
            .on_hover_text("0 is the material's own");
        });
    });
    ui.gated_ui(
        (kind != ContinuumKind::Slurry).then_some(NOT_SLURRY),
        |ui| {
            number(
                ui,
                "Viscosity",
                &mut next.viscosity,
                0.01,
                (0.0, 1.0e5),
                " Pa·s",
            );
        },
    );
    ui.gated_ui(mpm.then_some(NOT_LIQUID), |ui| liquid_rows(ui, next));
}

/// Keep Swirls, Splashiness, Even Particles, Surface Tension, Narrow
/// Band, Sticky Walls, Open Top (Liquid).
fn liquid_rows(ui: &mut Ui, next: &mut ContinuumSettings) {
    crate::option_row::check(ui, "Keep Swirls", &mut next.apic).on_hover_text(
        "Carries the liquid's turning between particles and grid (APIC): \
         swirls and splashes keep their shape. Off: the older FLIP blend \
         that Splashiness sets",
    );
    ui.gated_ui(next.apic.then_some(KEEPS_SWIRLS), |ui| {
        crate::option_row::field_row(ui, "Splashiness", |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut next.flip_ratio)
                    .speed(0.01)
                    .range(0.0..=1.0)
                    .max_decimals(3),
            )
            .on_hover_text("1 lively and splashy, 0 calm and thick");
        });
    });
    crate::option_row::check(ui, "Even Particles", &mut next.reseed).on_hover_text(
        "Refills the liquid where particles ran thin, thins out crowds and \
             keeps thin splashing sheets from tearing early",
    );
    crate::option_row::field_row(ui, "Surface Tension", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.surface_tension)
                .speed(0.001)
                .range(0.0..=MAX_SURFACE_TENSION)
                .max_decimals(4)
                .suffix(" N/m"),
        )
        .on_hover_text("Pulls drops round and holds thin streams together; water is 0.073");
    });
    crate::option_row::field_row(ui, "Narrow Band", |ui| {
        let mut band = f64::from(next.narrow_band);
        ui.add(
            crate::numeric_tab::DragValue::new(&mut band)
                .speed(0.1)
                .range(0.0..=f64::from(MAX_NARROW_BAND))
                .max_decimals(0),
        )
        .on_hover_text(
            "Voxels of particles under the surface; deeper liquid stays on the \
             grid, far cheaper for big bodies of water. 0 is off",
        );
        next.narrow_band = narrow_band(next.narrow_band, band);
    });
    crate::option_row::check(ui, "Sticky Walls", &mut next.no_slip)
        .on_hover_text("The liquid sticks to bodies instead of sliding along them");
    crate::option_row::check(ui, "Open Top", &mut next.open_top)
        .on_hover_text("Liquid that leaves through the domain's top is gone");
}

/// The band a drag left: whole voxels, and 1 (too thin to find the
/// surface in) jumps on to 2 going up and back to 0 going down.
fn narrow_band(old: u32, dragged: f64) -> u32 {
    match dragged.round().clamp(0.0, f64::from(MAX_NARROW_BAND)) as u32 {
        1 if old == 0 => 2,
        1 => 0,
        v => v,
    }
}

/// The one setting the tab changed this frame, as an edit.
fn continuum_change(old: &ContinuumSettings, new: &ContinuumSettings) -> Option<ContinuumEdit> {
    let domain = |c: &ContinuumSettings| c.domain_min.zip(c.domain_max);
    let edits = [
        (old.enabled != new.enabled).then_some(ContinuumEdit::Enabled(new.enabled)),
        (old.solver != new.solver).then_some(ContinuumEdit::Solver(new.solver)),
        (old.kind != new.kind).then_some(ContinuumEdit::Kind(new.kind)),
        (old.resolution != new.resolution).then_some(ContinuumEdit::Resolution(new.resolution)),
        (old.velocity != new.velocity).then_some(ContinuumEdit::Velocity(new.velocity)),
        (old.gravity_scale != new.gravity_scale)
            .then_some(ContinuumEdit::GravityScale(new.gravity_scale)),
        (domain(old) != domain(new)).then_some(ContinuumEdit::Domain(domain(new))),
        (old.domain_margin != new.domain_margin)
            .then_some(ContinuumEdit::DomainMargin(new.domain_margin)),
        (old.collide != new.collide).then_some(ContinuumEdit::Collide(new.collide)),
        (old.friction != new.friction).then_some(ContinuumEdit::Friction(new.friction)),
        (old.friction_angle != new.friction_angle)
            .then_some(ContinuumEdit::FrictionAngle(new.friction_angle)),
        (old.cohesion != new.cohesion).then_some(ContinuumEdit::Cohesion(new.cohesion)),
        (old.stiffness != new.stiffness).then_some(ContinuumEdit::Stiffness(new.stiffness)),
        (old.density != new.density).then_some(ContinuumEdit::Density(new.density)),
        (old.viscosity != new.viscosity).then_some(ContinuumEdit::Viscosity(new.viscosity)),
        (old.flip_ratio != new.flip_ratio).then_some(ContinuumEdit::FlipRatio(new.flip_ratio)),
        (old.no_slip != new.no_slip).then_some(ContinuumEdit::NoSlip(new.no_slip)),
        (old.open_top != new.open_top).then_some(ContinuumEdit::OpenTop(new.open_top)),
        (old.apic != new.apic).then_some(ContinuumEdit::Apic(new.apic)),
        (old.reseed != new.reseed).then_some(ContinuumEdit::Reseed(new.reseed)),
        (old.surface_tension != new.surface_tension)
            .then_some(ContinuumEdit::SurfaceTension(new.surface_tension)),
        (old.narrow_band != new.narrow_band).then_some(ContinuumEdit::NarrowBand(new.narrow_band)),
    ];
    edits.into_iter().flatten().next()
}

#[cfg(test)]
mod tests {
    use super::{MAX_NARROW_BAND, narrow_band};

    #[test]
    fn a_dragged_narrow_band_skips_one() {
        assert_eq!(narrow_band(0, 0.6), 2, "on from off");
        assert_eq!(narrow_band(2, 1.4), 0, "off from on");
        assert_eq!(narrow_band(2, 3.2), 3);
        assert_eq!(narrow_band(3, 99.0), MAX_NARROW_BAND);
    }
}
