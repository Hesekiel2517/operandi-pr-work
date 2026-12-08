//! Properties of a kit's material in the Shader Tree (kits::kit_materials
//! in the core): Enable and Opacity, then one row per value the kit
//! declares, in its order (the Kit Item tab's rows, kit_item_ui.rs). A
//! change is one undo step (a drag is one, SAFE-13), the same Replace
//! the other layers use. Its Material channels are the kit's stand-in
//! look and aren't shown: the kit's renderer draws the real material.
use crate::*;
use operandi_core::kits::kit_materials;
use operandi_core::shader_tree::{Node, ShaderTreeEdit};

impl Operandi {
    pub(crate) fn kit_material_rows(&mut self, ui: &mut Ui, node: &Node) {
        let Some(data) = node.extras.kit.as_deref() else {
            return;
        };
        let Some(kind) = kit_materials::kind(&data.kind) else {
            crate::form::rows::note(ui, &data.needs_text());
            return;
        };
        let items: Vec<(u64, String)> = std::iter::once((0, "(none)".to_owned()))
            .chain(
                self.editor
                    .scene
                    .items
                    .iter()
                    .map(|i| (i.id, i.name.clone())),
            )
            .collect();
        let mut edited = node.clone();
        let mut dragged = false;
        crate::option_row::check(ui, "Enable", &mut edited.layer.enable);
        crate::option_row::field_row(ui, "Opacity", |ui| {
            let mut pct = edited.layer.opacity * 100.;
            let r = ui.add(
                crate::numeric_tab::DragValue::new(&mut pct)
                    .range(0.0..=100.0)
                    .suffix(" %"),
            );
            dragged |= r.dragged();
            edited.layer.opacity = pct / 100.;
            r
        });
        let mut colour_line = None;
        crate::form::rows::section(ui, &kind.label, false, |ui| {
            for f in &kind.fields {
                let value = data.values.get(&f.key).cloned();
                let (r, next) = crate::items::kit_item_ui::field_row(ui, f, value, &items);
                dragged |= r.dragged();
                let Some(value) = next else { continue };
                if f.kind == "color" {
                    if let Ok([r, g, b]) = serde_json::from_value::<[f64; 3]>(value) {
                        colour_line = Some(format!(
                            "item.channel {} {{{r} {g} {b}}} layer:{}",
                            f.key, node.id
                        ));
                    }
                } else if let Ok(n) = kit_materials::with_value(&edited, &f.key, value) {
                    edited = n;
                }
            }
        });
        crate::form::rows::note(
            ui,
            "Cycles and the 3D view show this material's stand-in colour; the kit's renderer \
             renders the material itself.",
        );
        // A release can end a gesture without changing a value (SAFE-13).
        let dragging = dragged || ui.input(|i| i.pointer.any_down());
        let memo = ui.make_persistent_id(("kit-material-gesture", node.id));
        let continuing = dragging && ui.data(|d| d.get_temp::<bool>(memo)).unwrap_or(false);
        ui.data_mut(|d| {
            if !dragging || colour_line.is_some() {
                d.remove::<bool>(memo);
            } else if edited != *node {
                d.insert_temp(memo, true);
            }
        });
        if let Some(line) = colour_line {
            // UIC-160/161/224: record the channel command and fold its frames
            // with the gesture supplied by the swatch or picker.
            let previous = self.editor.history.undo_fold;
            self.editor.history.undo_fold = crate::colour_field::frame_gesture();
            self.execute_from(operandi_core::command_record::Source::Button, &line);
            self.editor.history.undo_fold = previous;
        } else if edited != *node {
            self.run(Command::ShaderTree(ShaderTreeEdit::Replace {
                node: edited,
                continuing,
            }));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, Pos2, RawInput};
    use operandi_core::kit_manifest::KitManifest;
    use serde_json::{Value, json};

    struct Panel {
        app: Operandi,
        ctx: egui::Context,
        layer: u64,
        previous_kinds: Vec<kit_materials::KitMaterialKind>,
    }

    impl Drop for Panel {
        fn drop(&mut self) {
            kit_materials::set_kit_material_kinds(std::mem::take(&mut self.previous_kinds));
        }
    }

    impl Panel {
        fn new() -> Self {
            let manifest = KitManifest::parse(
                r#"
                [kit]
                id = "swatch"
                name = "Swatch Test"
                version = "0.1.0"
                api_version = 3
                licence = "GPL-3.0-or-later"
                [[material]]
                name = "paint"
                label = "Swatch Test"
                [[material.field]]
                key = "tint"
                label = "Tint"
                kind = "color"
                default = [1.5, 2.0, 3.0]
            "#,
            )
            .unwrap();
            let mut app = Operandi::empty();
            let kind = kit_materials::KitMaterialKind::new(
                "swatch",
                "Swatch Test",
                &manifest.materials[0],
            );
            let layer = kit_materials::add(&mut app.editor.scene.shader_tree, &kind, None).unwrap();
            let previous_kinds = kit_materials::kit_material_kinds();
            kit_materials::set_kit_material_kinds(vec![kind]);
            Self {
                app,
                ctx: egui::Context::default(),
                layer,
                previous_kinds,
            }
        }

        fn draw(&mut self, events: Vec<Event>) -> egui::FullOutput {
            let node = self
                .app
                .editor
                .scene
                .shader_tree
                .get(self.layer)
                .unwrap()
                .clone();
            self.ctx.run(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    crate::colour_field::begin_frame();
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.set_width(380.);
                        self.app.kit_material_rows(ui, &node);
                    });
                },
            )
        }

        fn button(&mut self, pos: Pos2, button: PointerButton, pressed: bool) {
            self.draw(vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]);
        }

        fn swatch(&mut self) -> Pos2 {
            self.draw(vec![]);
            crate::ui_inventory::take_rects()["Tint"].center()
        }

        fn drag(&mut self, pos: Pos2) {
            self.button(pos, PointerButton::Primary, true);
            for dx in [12., 24., 36.] {
                self.draw(vec![Event::PointerMoved(pos + egui::vec2(dx, 0.))]);
            }
            self.button(pos + egui::vec2(36., 0.), PointerButton::Primary, false);
        }

        fn colour(&self) -> Value {
            self.app
                .editor
                .scene
                .shader_tree
                .get(self.layer)
                .unwrap()
                .extras
                .kit
                .as_ref()
                .unwrap()
                .values["tint"]
                .clone()
        }
    }

    #[test]
    fn kit_colour_swatch_edits_resets_and_undoes_hdr() {
        let _table = crate::render_kit_tests::TABLE
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut panel = Panel::new();
        let at = panel.swatch();
        panel.drag(at);
        let edited = panel.colour();
        assert_eq!(edited[0], json!(1.5));
        assert!(edited[1].as_f64().unwrap() > 2.);
        assert_eq!(edited[2], json!(3.));
        panel.button(at, PointerButton::Secondary, true);
        panel.button(at, PointerButton::Secondary, false);
        let out = panel.draw(vec![]);
        let reset = out
            .shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Reset to Default" => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                }
                _ => None,
            })
            .expect("Reset to Default on the kit swatch");
        panel.button(reset, PointerButton::Primary, true);
        panel.button(reset, PointerButton::Primary, false);
        assert_eq!(panel.colour(), json!([1.5, 2.0, 3.0]));
        panel.app.run(Command::Undo);
        assert_eq!(panel.colour(), edited);
    }

    #[test]
    fn two_kit_colour_drags_have_separate_undo_steps() {
        let _table = crate::render_kit_tests::TABLE
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut panel = Panel::new();
        let at = panel.swatch();
        let before = panel.colour();
        panel.drag(at);
        let first = panel.colour();
        panel.drag(at);
        assert_ne!(first, before);
        let final_colour = panel.colour();
        assert_ne!(final_colour, first);
        let record = panel
            .app
            .history
            .log
            .records
            .back()
            .expect("last swatch edit");
        assert!(
            record.ok && record.line.starts_with("item.channel name:tint "),
            "{record:?}"
        );
        let replay = record.line.clone();
        panel.app.run(Command::Undo);
        assert_eq!(panel.colour(), first);
        panel.app.run(Command::Undo);
        assert_eq!(panel.colour(), before);
        panel.app.execute(&replay);
        assert_eq!(panel.colour(), final_colour);
    }
}
