//! Static Mesh items in the app (huge-scene-memory spec, HS-14): the
//! Items list's Change Type submenu. The rule that nothing edits a static
//! mesh, and `item.setType` for scripts, are core's (static_mesh.rs). And a
//! mesh's Keep Copies in Place row, for its Mesh Instances (center_pivot.rs).
use crate::controls::unavailable::Gate;
use crate::*;
use operandi_core::item_common::ItemCommonEdit;

impl Operandi {
    /// The Change Type submenu of a mesh item's row menu (HS-14): Mesh or
    /// Static Mesh, for every selected item when the clicked one is
    /// selected (as Lock and Editor Color). Nothing for other item kinds.
    pub(crate) fn change_type_menu(&mut self, ui: &mut Ui, item: &operandi_core::scene::Item) {
        if !item.is_mesh() || item.instance_of.is_some() {
            return;
        }
        let now = item.is_static_mesh();
        let mut picked = None;
        ui.menu_button("Change Type", |ui| {
            for (label, to) in [("Mesh", false), ("Static Mesh", true)] {
                let text = format!("{}{label}", if to == now { "✓ " } else { "   " });
                if ui.gated(None, Button::new(text)).clicked() {
                    picked = Some(to);
                    ui.close();
                }
            }
        });
        if let Some(to) = picked.filter(|to| *to != now) {
            let items = self.menu_targets(item.id);
            self.set_static_mesh(items, to);
        }
    }

    /// Change `items` to Static Meshes (`on`) or editable meshes: one
    /// undo step.
    pub(crate) fn set_static_mesh(&mut self, items: Vec<u64>, on: bool) {
        self.run(Command::EditItemCommon {
            items,
            edit: ItemCommonEdit::StaticMesh(on),
        });
    }

    /// Keep Copies in Place on a mesh that has Mesh Instances (or has it on
    /// from when it had some): the Instancer's setting of the same name.
    pub(crate) fn keep_copies_row(&mut self, ui: &mut Ui, item: &operandi_core::Item) {
        let mut on = item.common.keep_copies_in_place;
        let scene = &self.editor.scene;
        let has_instances = || {
            let shown = |i: &operandi_core::Item| i.instance_of.is_some();
            let mut instances = scene.items.iter().filter(|i| shown(i));
            instances.any(|i| scene.instance_source(i.id) == Some(item.id))
        };
        if !item.is_instance_source() || !(on || has_instances()) {
            return;
        }
        crate::form::rows::status(on);
        if crate::option_row::check(ui, "Keep Copies in Place", &mut on)
            .on_hover_text(
                "This mesh's instances stay where they are when its center moves. \
                 Off: they move against it, so the new center sits where the old one was",
            )
            .changed()
        {
            self.run(Command::EditItemCommon {
                items: vec![item.id],
                edit: ItemCommonEdit::KeepCopies(on),
            });
        }
    }
}
