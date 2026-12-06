//! Static Mesh items in the app (huge-scene-memory spec, HS-14): the
//! Items list's Change Type submenu. The rule that nothing edits a static
//! mesh, and `item.setType` for scripts, are core's (static_mesh.rs).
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
}
