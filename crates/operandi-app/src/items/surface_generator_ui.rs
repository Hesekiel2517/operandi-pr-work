//! The Surface Generator tab in Properties (surface_generator.rs, RP-Q3):
//! Source, Spacing, Seed and Align to Normal. Each change is one undo step
//! (`Command::SetSurfaceGenerator`); a field drag ends as one step too.
//! Rows use the option-row layout of the other item tabs (UIC-87, UIC-100).
use crate::unavailable::Gate;
use crate::*;
use operandi_core::duplication::surface_generator;

pub(crate) const SURFACE_GENERATOR_TAB: &str = "Surface Generator";

impl Operandi {
    pub(crate) fn surface_generator_properties(&mut self, ui: &mut Ui, item: &operandi_core::Item) {
        let Some(current) = item.surface_generator.as_deref().cloned() else {
            return;
        };
        let mut next = current.clone();
        let scene = &self.editor.scene;
        let count = surface_generator::generated_count(scene, item.id);
        // Source: any real mesh, "(none)" (id 0) first.
        let meshes: Vec<(u64, String)> = std::iter::once((0, "(none)".to_string()))
            .chain(
                scene
                    .items
                    .iter()
                    .filter(|i| i.is_mesh() && i.environment.is_none() && i.id != item.id)
                    .map(|i| (i.id, i.name.clone())),
            )
            .collect();
        let users: Vec<String> = scene
            .items
            .iter()
            .filter(|i| {
                i.replicator
                    .as_ref()
                    .is_some_and(|r| r.point_source == item.id)
            })
            .map(|i| i.name.clone())
            .collect();
        crate::form::rows::section(ui, SURFACE_GENERATOR_TAB, false, |ui| {
            ui.gated_ui(None, |ui| {
                let source: Vec<(u64, &str)> =
                    meshes.iter().map(|(id, n)| (*id, n.as_str())).collect();
                crate::option_row::choice(
                    ui,
                    "surface-generator-source",
                    "Source",
                    &mut next.source,
                    &source,
                )
                .response
                .on_hover_text("The mesh whose polygons the points spread over");
                ui.horizontal(|ui| {
                    crate::option_row::label(ui, "Spacing");
                    crate::option_row::fill(ui, |ui| {
                        ui.add(
                            crate::numeric_tab::DragValue::new(&mut next.spacing)
                                .range(surface_generator::MIN_SPACING..=1e6)
                                .speed(0.01)
                                .suffix(" m"),
                        )
                        .on_hover_text(
                            "Average distance between points; smaller adds points and keeps \
                             the ones already there",
                        );
                    });
                });
                ui.horizontal(|ui| {
                    crate::option_row::label(ui, "Seed");
                    crate::option_row::fill(ui, |ui| {
                        ui.add(crate::numeric_tab::DragValue::new(&mut next.seed).speed(1.))
                            .on_hover_text("Where the points land; the same Seed repeats them");
                    });
                });
                crate::option_row::check(ui, "Align to Normal", &mut next.align_to_normal)
                    .on_hover_text("Each point's Y axis follows its polygon's normal");
                crate::form::rows::note(
                    ui,
                    &format!(
                        "{} points.",
                        operandi_core::polygon_subdivide::group_thousands(count)
                    ),
                );
                if users.is_empty() {
                    ui.weak("Pick this generator as an Instancer's Point Source to place copies.");
                } else {
                    ui.weak(format!("Used by {}.", users.join(", ")));
                }
            });
        });
        // A field drag is one undo step: every change while the button is
        // held folds into the step the press started.
        if ui.input(|i| i.pointer.primary_pressed()) {
            self.fold_serial = self.fold_serial.wrapping_add(1);
        }
        if next != current && next.validate().is_ok() {
            let held = ui.input(|i| i.pointer.primary_down());
            let gesture = 0x5F6E_0000_0000_0000 ^ self.fold_serial;
            let previous = if held {
                self.editor.history.undo_fold.replace(gesture)
            } else {
                self.editor.history.undo_fold
            };
            self.run(Command::SetSurfaceGenerator {
                item: item.id,
                settings: Box::new(next),
            });
            self.editor.history.undo_fold = previous;
        }
    }
}
