//! Shift+A follows the pointer (#1285, Leo): Frame Selection over a 3D
//! view frames the selection there, as before; over the Items list or the
//! Shader Tree it scrolls that list to the selection, opening the
//! collapsed rows above it, and leaves the views alone. A and Shift+A
//! over the Schematic (#874) and a UV view (UVV-05) keep their own
//! framing. Frame All (A) over a list still frames the views.
use crate::items::items_tree::ItemKey;
use crate::materials::shading_panel::ShaderKey;
use crate::*;

/// Where Frame Selection acts, from the pointer at the key press.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FramePanel {
    /// The 3D views (and the Schematic and UV views' own framing).
    #[default]
    Views,
    ItemsList,
    ShaderTree,
}

impl Operandi {
    /// Shows the selection in the list under the pointer. Returns false
    /// when the views should frame it instead.
    pub(crate) fn frame_in_panel(&mut self) -> bool {
        match self.frame_panel {
            FramePanel::Views => false,
            FramePanel::ItemsList => {
                self.show_selection_in_items_list();
                true
            }
            FramePanel::ShaderTree => {
                self.show_selection_in_shader_tree();
                true
            }
        }
    }

    /// The selected item's row in the Items list: its parents opened and
    /// the row scrolled into view (the primary item, else the first).
    fn show_selection_in_items_list(&mut self) {
        let scene = &self.editor.scene;
        let Some(item) = scene
            .selection
            .item
            .or_else(|| scene.selected_items().first().copied())
        else {
            self.status = "Frame Selection: no item is selected".into();
            return;
        };
        let mut parent = scene.item(item).and_then(|i| i.parent);
        while let Some(id) = parent {
            self.collapsed_items.remove(&id);
            parent = scene.item(id).and_then(|i| i.parent);
        }
        self.scene_collapsed = false;
        let tab = self.scenes.tabs[self.scenes.active].id;
        self.items_tree.scroll_to = Some(ItemKey::Item(tab, item));
    }

    /// The selected Shader Tree layer's row: its folders and groups opened
    /// (as #1230 does for a picked material) and the row scrolled into
    /// view.
    fn show_selection_in_shader_tree(&mut self) {
        let Some(&layer) = self.shading.selected.first() else {
            self.status = "Frame Selection: no Shader Tree layer is selected".into();
            return;
        };
        self.shading
            .reveal_layers(&self.editor.scene.shader_tree, &[layer]);
        self.shading.tree.scroll_to = Some(ShaderKey::Layer(layer));
    }
}
