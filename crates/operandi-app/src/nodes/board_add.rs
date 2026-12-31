//! The Add Node browser on a Material Group's board: core's value and
//! texture nodes under Nodes, and one more root per turned-on kit with its
//! materials and node kinds in the kit's own folders. Tab over the board
//! or Add Node… on empty space opens it; its search covers everything.
use crate::add_browser::{Catalog, Entry};
use crate::nodes::node_edit_ui::BoardAction;
use crate::*;
use operandi_core::kits::kit_material_menu::{KitLayerEntry, kit_layer_menus};
use operandi_core::kits::kit_materials;
use operandi_core::node_view::{self, NodeEdit};
use operandi_core::shader_tree::NodeId;

/// The Add browser's key for a material board, and its built-in root.
const KEY: &str = "material-board-add";
const ROOT: &str = "Nodes";
/// A kit root's folder for materials.
const MATERIALS: &str = "Materials";
/// Before a kit kind's id in an entry's id; free nodes have their type's
/// place in the catalogue instead.
const KIT: &str = "kit:";

/// Everything a Material Group's board can hold.
pub(crate) fn catalog() -> Catalog {
    let mut roots = vec![ROOT.to_owned()];
    let mut entries: Vec<Entry> = node_view::CATALOG
        .iter()
        .enumerate()
        .map(|(i, k)| Entry {
            id: i.to_string(),
            label: k.label.into(),
            folder: vec![ROOT.into(), k.menu.into()],
            icon: None,
        })
        .collect();
    for kit in kit_layer_menus(&kit_materials::kit_material_kinds()) {
        let mut put = |folder: Option<&str>, list: &[KitLayerEntry]| {
            entries.extend(list.iter().map(|e| {
                Entry {
                    id: format!("{KIT}{}", e.kind),
                    label: e.label.clone(),
                    folder: std::iter::once(kit.name.clone())
                        .chain(folder.map(str::to_owned))
                        .collect(),
                    icon: None,
                }
            }));
        };
        put(Some(MATERIALS), &kit.materials);
        put(None, &kit.nodes);
        for (folder, list) in &kit.folders {
            put(Some(folder), list);
        }
        if !roots.contains(&kit.name) {
            roots.push(kit.name.clone());
        }
    }
    Catalog {
        noted_roots: roots[1..].to_vec(),
        roots,
        entries,
        plain: false,
    }
}

impl Operandi {
    /// Opens the browser at `screen`; what is picked goes to `page`.
    pub(crate) fn board_add_open(&mut self, group: NodeId, screen: Pos2, page: Pos2) {
        let (state, anchor) = self
            .add_browsers
            .entry(KEY)
            .or_insert_with(|| (Default::default(), Rect::NOTHING));
        state.open = true;
        state.opened();
        *anchor = Rect::from_min_size(screen, Vec2::ZERO);
        self.graph_window.board.adding = Some((group, page));
    }

    /// Shows the open browser on `group`'s board and adds what is picked.
    pub(crate) fn board_add_browser(&mut self, ctx: &Context, group: NodeId) {
        let Some((on, page)) = self.graph_window.board.adding else {
            return;
        };
        // Another material came to the front: what is picked would land out
        // of sight.
        let picked = (on == group)
            .then(|| self.show_add_browser(ctx, KEY, "Add Node", catalog()))
            .flatten();
        let open = self.add_browsers.get(KEY).is_some_and(|(s, _)| s.open);
        if picked.is_some() || !open || on != group {
            self.graph_window.board.adding = None;
            if let Some((state, _)) = self.add_browsers.get_mut(KEY) {
                state.close();
            }
        }
        if let Some(id) = picked {
            self.board_add_picked(group, &id, page);
        }
    }

    /// Adds catalogue entry `id` to `group` at `page`.
    pub(crate) fn board_add_picked(&mut self, group: NodeId, id: &str, page: Pos2) {
        let at = [f64::from(page.x), f64::from(page.y)];
        if let Some(kind) = id.strip_prefix(KIT) {
            self.board_add_kit(group, kind, at);
        } else if let Some(k) = id
            .parse()
            .ok()
            .and_then(|i: usize| node_view::CATALOG.get(i))
        {
            let edit = NodeEdit::Add {
                category: k.category.into(),
                ty: k.ty.into(),
                at,
            };
            self.apply_board_actions(group, vec![BoardAction::Edit(edit)]);
        }
    }

    /// Adds kit kind `kind` to `group` with its box at `at`: one command
    /// and one undo step (UIC-160). The new box and layer are selected.
    pub(crate) fn board_add_kit(&mut self, group: NodeId, kind: &str, at: [f64; 2]) {
        let line = format!(
            "operandi.shader.create {kind} layer:{group} x:{} y:{}",
            at[0].round(),
            at[1].round()
        );
        if self
            .execute_reporting(operandi_core::Source::Menu, &line)
            .is_ok()
        {
            self.show_new_kit_layer(kind);
            let new = self.shading.selected.first();
            self.graph_window.board.selected = new.map(|&id| node_view::layer_name(id));
        }
    }
}
