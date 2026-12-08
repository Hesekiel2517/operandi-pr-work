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
        crate::form::rows::section(ui, &kind.label, false, |ui| {
            for f in &kind.fields {
                let value = data.values.get(&f.key).cloned();
                let (r, next) = crate::items::kit_item_ui::field_row(ui, f, value, &items);
                dragged |= r.dragged();
                if let Some(v) = next
                    && let Ok(n) = kit_materials::with_value(&edited, &f.key, v)
                {
                    edited = n;
                }
            }
        });
        crate::form::rows::note(
            ui,
            "Cycles and the 3D view show this material's stand-in colour; the kit's renderer \
             renders the material itself.",
        );
        if edited == *node {
            return;
        }
        // One undo step per drag (SAFE-13), as the other layer rows.
        let dragging = dragged || ui.input(|i| i.pointer.any_down());
        let memo = ui.make_persistent_id(("kit-material-gesture", node.id));
        let continuing = dragging && ui.data(|d| d.get_temp::<bool>(memo)).unwrap_or(false);
        ui.data_mut(|d| {
            if dragging {
                d.insert_temp(memo, true);
            } else {
                d.remove::<bool>(memo);
            }
        });
        self.run(Command::ShaderTree(ShaderTreeEdit::Replace {
            node: edited,
            continuing,
        }));
    }
}
