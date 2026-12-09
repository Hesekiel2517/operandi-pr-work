//! The Push Apart tab in Properties (push_apart.rs, RP2-Q07): Input, Shape,
//! Mode, Padding, Iterations and Remove Leftovers. Each change is one undo
//! step (`Command::SetPushApart`); a field drag ends as one step too.
//! Rows use the option-row layout of the other item tabs (UIC-87, UIC-100).
use crate::unavailable::Gate;
use crate::*;
use operandi_core::duplication::push_apart::{self, Mode, Shape};

pub(crate) const PUSH_APART_TAB: &str = "Push Apart";

impl Operandi {
    pub(crate) fn push_apart_properties(&mut self, ui: &mut Ui, item: &operandi_core::Item) {
        let Some(current) = item.push_apart.as_deref().cloned() else {
            return;
        };
        let mut next = current.clone();
        let scene = &self.editor.scene;
        // Input: generators, meshes and other Push Aparts that don't read
        // this one; "(none)" (id 0) first.
        let inputs: Vec<(u64, String)> = std::iter::once((0, "(none)".to_string()))
            .chain(
                scene
                    .items
                    .iter()
                    .filter(|i| {
                        i.id != item.id
                            && i.environment.is_none()
                            && push_apart::can_feed(scene, item.id, i.id)
                    })
                    .map(|i| (i.id, i.name.clone())),
            )
            .collect();
        let shaper = push_apart::shaping_instancer(scene, item.id)
            .and_then(|id| scene.item(id))
            .map(|i| i.name.clone());
        let before = operandi_core::duplication::point_set::count_of(scene, item.id);
        let after = operandi_core::duplication::point_set::of_item(
            scene,
            item.id,
            operandi_core::replicator::MAX_COPIES,
        )
        .map_or(0, |s| s.len());
        let section = ui.scope(|ui| {
            crate::form::rows::section(ui, PUSH_APART_TAB, false, |ui| {
                ui.gated_ui(None, |ui| {
                    let names: Vec<(u64, &str)> =
                        inputs.iter().map(|(id, n)| (*id, n.as_str())).collect();
                    crate::option_row::choice(
                        ui,
                        "push-apart-input",
                        "Input",
                        &mut next.input,
                        &names,
                    )
                    .response
                    .on_hover_text("The generator or mesh whose points come in");
                    let shapes: Vec<(Shape, &str)> =
                        Shape::ALL.iter().map(|s| (*s, s.label())).collect();
                    crate::option_row::choice(
                        ui,
                        "push-apart-shape",
                        "Shape",
                        &mut next.shape,
                        &shapes,
                    )
                    .response
                    .on_hover_text(
                        "Sphere: round the prototype's box. Footprint: its width only, so tall \
                         copies stand closer. Detailed: up to 27 spheres following its mesh",
                    );
                    let modes: Vec<(Mode, &str)> =
                        Mode::ALL.iter().map(|m| (*m, m.label())).collect();
                    crate::option_row::choice(
                        ui,
                        "push-apart-mode",
                        "Mode",
                        &mut next.mode,
                        &modes,
                    )
                    .response
                    .on_hover_text(
                        "Push Apart moves overlapping points apart; Remove Overlaps drops them",
                    );
                    ui.horizontal(|ui| {
                        crate::option_row::label(ui, "Padding");
                        crate::option_row::fill(ui, |ui| {
                            ui.add(
                                crate::numeric_tab::DragValue::new(&mut next.padding)
                                    .range(0.0..=1e6)
                                    .speed(0.01)
                                    .suffix(" m"),
                            )
                            .on_hover_text("Extra room kept between copies");
                        });
                    });
                    let only_push = (next.mode != Mode::PushApart)
                        .then_some("Remove Overlaps moves nothing, so it has no rounds");
                    ui.gated_ui(only_push, |ui| {
                        ui.horizontal(|ui| {
                            crate::option_row::label(ui, "Iterations");
                            crate::option_row::fill(ui, |ui| {
                                ui.add(
                                    crate::numeric_tab::DragValue::new(&mut next.iterations)
                                        .range(1..=push_apart::MAX_ITERATIONS)
                                        .speed(0.2),
                                )
                                .on_hover_text(
                                    "Rounds of pushing; more spreads crowded spots further",
                                );
                            });
                        });
                        crate::option_row::check(
                            ui,
                            "Remove Leftovers",
                            &mut next.remove_leftovers,
                        )
                        .on_hover_text("Drop points still overlapping after the last round");
                    });
                    let group = operandi_core::polygon_subdivide::group_thousands;
                    crate::form::rows::note(
                        ui,
                        &format!(
                            "{} of {} points kept.",
                            group(after as u64),
                            group(before as u64)
                        ),
                    );
                    match &shaper {
                        Some(name) => ui.weak(format!("Shapes from {name}'s prototypes.")),
                        None => ui.weak(
                            "Pick this Push Apart as an Instancer's Point Source; its prototypes \
                         give the shapes.",
                        ),
                    };
                });
            });
        });
        // UIC-301: the Properties rows open their command’s guide page.
        self.help_region(
            section.response.rect.intersect(ui.clip_rect()),
            "operandi.pushApart.set",
        );
        // A field drag is one undo step: every change while the button is
        // held folds into the step the press started.
        if ui.input(|i| i.pointer.primary_pressed()) {
            self.fold_serial = self.fold_serial.wrapping_add(1);
        }
        if next != current && next.validate().is_ok() {
            let held = ui.input(|i| i.pointer.primary_down());
            let gesture = 0x9A27_0000_0000_0000 ^ self.fold_serial;
            let previous = if held {
                self.editor.history.undo_fold.replace(gesture)
            } else {
                self.editor.history.undo_fold
            };
            self.execute_instancer_settings("operandi.pushApart.set", item.id, &next);
            self.editor.history.undo_fold = previous;
        }
    }
}
