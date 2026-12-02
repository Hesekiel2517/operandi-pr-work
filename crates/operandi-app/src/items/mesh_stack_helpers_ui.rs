//! Stack Helpers in the Items list (BEHAVIOR-MESHOP-SELECTIONS MSS-50,
//! MSS-51; step 8 of the selections plan).
//!
//! Selection items are not scene items (MSS-Q01): they have no transform
//! and never render, so they never get an Items row of their own (MSS-50).
//! Instead a mesh whose operations use selections gets a **Stack Helpers**
//! row after its operations, closed by default. Opened, it lists each
//! selection item the mesh's operations use, once, in the order the stack
//! first uses them (bottom op first, bottom row first, MSS-11). A click on
//! one selects the mesh, picks the first op that uses it and brings up
//! that row's Properties tab (MSS-03). An item other meshes' ops use too
//! says so (MSS-21).
//!
//! Provisional (MSS-Q09): falloff items stay ordinary items in the list,
//! even when only one mesh's stack uses them.
use crate::items_tree::ItemKey;
use crate::tree_list::{Selected, TreeRow};
use crate::*;
use operandi_core::mesh_stack_editor::OpRef;

/// The Stack Helpers row's name (MSS-51).
pub(crate) const STACK_HELPERS: &str = "Stack Helpers";

/// The selection items mesh `mesh`'s ops use, once each, in first-use
/// order (bottom op first, bottom row first), with the first (op, row)
/// that uses each.
pub(crate) fn mesh_helpers(item: &operandi_core::Item) -> Vec<(u64, OpRef, usize)> {
    let mut out: Vec<(u64, OpRef, usize)> = Vec::new();
    let Some(stack) = item.mesh_stack.as_ref() else {
        return out;
    };
    for op in &stack.ops {
        for (n, link) in op.selection.iter().enumerate() {
            if out.iter().all(|(id, ..)| *id != link.item) {
                let at = OpRef {
                    item: item.id,
                    op: op.id,
                };
                out.push((link.item, at, n));
            }
        }
    }
    out
}

impl Operandi {
    /// The Stack Helpers row under mesh `item`, and its children when open.
    pub(crate) fn stack_helper_rows(
        &self,
        scene: u64,
        item: &operandi_core::Item,
        depth: usize,
        rows: &mut Vec<TreeRow<ItemKey>>,
    ) {
        let helpers = mesh_helpers(item);
        if helpers.is_empty() {
            return;
        }
        let key = ItemKey::Helpers(scene, item.id);
        let open = self.mesh_stack_toggled.open_helpers.contains(&item.id);
        let mut row = TreeRow::new(key, depth, STACK_HELPERS, 3);
        row.icon = tree_list::RowIcon::Icon(icons::Icon::TreeGroup);
        row.disclosure = Some(open);
        row.style.dimmed = true;
        row.fixed = true;
        row.tip = Some(format!(
            "The selections this mesh's operations use ({})",
            helpers.len()
        ));
        rows.push(row);
        if !open {
            return;
        }
        let scene_data = &self.editor.scene;
        for (id, ..) in helpers {
            let key = ItemKey::Helper(scene, item.id, id);
            let name = scene_data
                .selection_items
                .get(id)
                .map_or_else(|| "(missing selection)".to_owned(), |i| i.name.clone());
            let others = scene_data
                .selection_item_users(id)
                .iter()
                .filter(|u| u.item != item.id)
                .count();
            let name = if others > 0 {
                format!("{name} · shared")
            } else {
                name
            };
            let mut row = TreeRow::new(key, depth + 1, name, 3);
            row.icon = tree_list::RowIcon::Icon(icons::Icon::TagSelectionSet);
            row.selected = if self.rig_row == Some(key) {
                Selected::Primary
            } else {
                Selected::No
            };
            row.fixed = true;
            row.tip = Some(if others > 0 {
                format!("A selection, also used by {others} operation(s) on other meshes")
            } else {
                "A selection: its values show in Properties".into()
            });
            rows.push(row);
        }
    }

    /// Opens or closes mesh `mesh`'s Stack Helpers row.
    pub(crate) fn toggle_stack_helpers(&mut self, mesh: u64) {
        let open = &mut self.mesh_stack_toggled.open_helpers;
        if !open.remove(&mesh) {
            open.insert(mesh);
        }
    }

    /// A click on a Stack Helpers row (selects the mesh) or one of its
    /// selections (also picks the first op row that uses it, MSS-51).
    pub(crate) fn stack_helper_click(&mut self, key: ItemKey) {
        let (mesh, helper) = match key {
            ItemKey::Helpers(_, mesh) => (mesh, None),
            ItemKey::Helper(_, mesh, id) => (mesh, Some(id)),
            _ => return,
        };
        self.run(Command::SelectItem(Some(mesh)));
        self.rig_row = Some(key);
        let Some(id) = helper else {
            return;
        };
        let first = self
            .editor
            .scene
            .item(mesh)
            .map(mesh_helpers)
            .and_then(|h| h.into_iter().find(|(i, ..)| *i == id));
        if let Some((_, op, n)) = first {
            self.pick_op_selection(op, n);
        }
    }
}
