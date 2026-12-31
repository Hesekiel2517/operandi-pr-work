//! Kit item commands (kits::kit_items): a new item of a kit's kind and a
//! change to one of its values. The last group of the scene item
//! commands (editor/dispatch_items.rs). It lives with the kits so the
//! editor doesn't reach up into them (docs/AREA_DEPENDENCIES.md).
use crate::editor::Editor;
use crate::{Command, Result};

impl Editor {
    /// One new item of a turned-on kit's kind `id`, placed as Add Item
    /// places one beside `anchor`, alone selected. Returns the undo step's
    /// label.
    pub(crate) fn add_kit_item_beside(
        &mut self,
        id: &str,
        anchor: Option<u64>,
    ) -> Result<&'static str> {
        let kind = super::kit_items::kind(id)
            .ok_or_else(|| format!("No turned-on kit has item type {id}"))?;
        let next = self.scene.next_id.max(self.next_item_id);
        self.scene.next_id = next;
        let render_camera = self.scene.render_camera();
        let item = self.scene.add_kit_item(&kind)?;
        self.scene.place_new_item(anchor, render_camera);
        self.scene.select_item(Some(item));
        self.next_item_id = self.scene.next_id;
        Ok("New Kit Item")
    }

    /// Kit items. Returns the undo step's label.
    pub(crate) fn item_command_kit(&mut self, cmd: Command) -> Result<&'static str> {
        Ok(match cmd {
            Command::AddKitMaterial { kind, selected, at } => {
                let kind = crate::kits::kit_materials::kind(&kind)
                    .ok_or_else(|| format!("No turned-on kit has material type {kind}"))?;
                self.scene.map_materials_into_default_tree()?;
                let tree = &mut self.scene.shader_tree;
                let layer = crate::kits::kit_materials::add(tree, &kind, selected)?;
                if let Some(at) = at {
                    let group = tree
                        .material_group_of(layer)
                        .ok_or("Only a layer in a Material Group has a place on a board")?;
                    let places = vec![(crate::node_view::layer_name(layer), at)];
                    tree.edit_nodes(
                        group,
                        crate::node_view::NodeEdit::Move {
                            places,
                            continuing: false,
                        },
                    )?;
                }
                "Add Kit Material"
            }
            Command::SetKitItemValue { item, key, value } => {
                self.scene.set_kit_item_value(item, &key, value)?;
                "Kit Item Value"
            }
            _ => return Err("Unsupported command".into()),
        })
    }
}
