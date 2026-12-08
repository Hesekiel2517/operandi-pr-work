//! The Vertex Maps panel (#147): every vertex map of the active mesh as a
//! list, one group per kind (Weight, UV, Morph, Color, Normal, Other),
//! built on the shared tree list (UI bible §10, UIC-130).
//!
//! - A click selects a map. A weight map becomes the selected weight map
//!   (`SelectWeightMap`, what Vertex Map falloffs and weight tools read); a
//!   UV map becomes the current UV map, as in the UV Maps panel.
//! - A double-click on a UV map opens the UV Editor on it (UIC-207).
//! - Rename (click-pause-click or the menu, UIC-39) and Delete run the
//!   Statistics panel's commands (`operandi.statistics.rename` / `.delete`
//!   with a `vertices.map:` row), so the History, macros and scripts see
//!   the same lines.
use crate::tree_list::{self, Cell, ClickHow, Column, RowIcon, Selected, TreeEvent, TreeHooks};
use crate::tree_list::{TreeRow, TreeSpec};
use crate::*;
use operandi_core::statistics::{MapKind, Row, map_names};
use operandi_core::uv_maps::{UvMapEdit, current_map};
use std::collections::BTreeSet;

/// The panel's view state (not part of the document, not undone).
#[derive(Default)]
pub(crate) struct VertexMapsPanel {
    pub tree: tree_list::TreeState<usize>,
    /// Kinds whose group is closed.
    pub closed: BTreeSet<MapKind>,
    /// Maps picked in the list, beyond the selected weight and UV maps.
    pub picked: Vec<(MapKind, String)>,
}

/// One line of the list: a kind's group, or a map in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Entry {
    Group(MapKind),
    Map(MapKind, String),
}

/// A kind's group name.
pub(crate) fn group_name(kind: MapKind) -> String {
    format!("{} Maps", kind.label())
}

/// The list's lines for `mesh`, in kind order (MapKind::ALL) and name
/// order within a kind; a closed group shows no maps. Kinds the mesh has
/// no map of are left out.
pub(crate) fn entries(
    mesh: Option<&operandi_core::Mesh>,
    closed: &BTreeSet<MapKind>,
) -> Vec<Entry> {
    let Some(mesh) = mesh else {
        return Vec::new();
    };
    let maps = map_names(mesh);
    let mut out = Vec::new();
    for kind in MapKind::ALL {
        let names: Vec<&String> = maps
            .iter()
            .filter(|(k, _)| *k == kind)
            .map(|(_, n)| n)
            .collect();
        if names.is_empty() {
            continue;
        }
        out.push(Entry::Group(kind));
        if !closed.contains(&kind) {
            out.extend(names.into_iter().map(|n| Entry::Map(kind, n.clone())));
        }
    }
    out
}

fn spec() -> TreeSpec {
    TreeSpec {
        id: "vertex-maps-tree",
        columns: vec![Column::name()],
        own_search: false,
        last_fills: false,
    }
}

/// The list's right-click menu: Rename and Delete on a map.
struct Hooks<'a> {
    app: &'a mut Operandi,
    entries: Vec<Entry>,
}

impl TreeHooks<usize> for Hooks<'_> {
    fn has_row_menu(&self, key: usize) -> bool {
        self.app.editor.session.live.is_none()
            && matches!(self.entries.get(key), Some(Entry::Map(..)))
    }
    fn row_menu(&mut self, ui: &mut Ui, key: usize, rename: &mut dyn FnMut()) {
        self.app.menu_owned_input = true;
        let Some(Entry::Map(kind, name)) = self.entries.get(key).cloned() else {
            return;
        };
        if ui.button("Rename…").clicked() {
            rename();
            ui.close();
        }
        if ui
            .button("Delete")
            .on_hover_text("Remove this map from the mesh; its points stay")
            .clicked()
        {
            let row = Row::VertexMap(kind, name);
            self.app
                .execute(&format!("operandi.statistics.delete row:{{{row}}}"));
            ui.close();
        }
    }
}

impl Operandi {
    /// The Vertex Maps panel's body.
    pub(crate) fn vertex_maps_panel(&mut self, ui: &mut Ui, _area: Rect) {
        let idle = self.editor.session.live.is_none();
        let mut panel = std::mem::take(&mut self.vertex_maps);
        let mesh = self.editor.scene.active().filter(|i| i.is_mesh());
        let list = entries(mesh.map(|i| &*i.mesh), &panel.closed);
        // Picks of maps that are gone (deleted, renamed, another mesh)
        // drop out; a closed group's picks stay.
        let all = entries(mesh.map(|i| &*i.mesh), &BTreeSet::new());
        panel
            .picked
            .retain(|p| all.contains(&Entry::Map(p.0, p.1.clone())));
        let current_uv = mesh.and_then(|i| current_map(&i.mesh));
        let weight = self.editor.selected_weight_map.clone();
        if mesh.is_none() {
            ui.weak("Select a mesh to see its vertex maps");
        } else if list.is_empty() {
            ui.weak("This mesh has no vertex maps");
        }
        tree_list::tool_row(ui, &mut panel.tree, true, |_, _| {});
        let rows: Vec<TreeRow<usize>> = list
            .iter()
            .enumerate()
            .map(|(k, entry)| match entry {
                Entry::Group(kind) => {
                    let mut row = TreeRow::new(k, 0, group_name(*kind), 1);
                    row.icon = RowIcon::Icon(crate::icons::Icon::TreeFolder);
                    row.disclosure = Some(!panel.closed.contains(kind));
                    row.draggable = false;
                    row.cells = vec![Cell::Empty];
                    row
                }
                Entry::Map(kind, name) => {
                    let mut row = TreeRow::new(k, 1, name.clone(), 1);
                    if *kind == MapKind::Uv {
                        row.icon = RowIcon::Icon(crate::icons::Icon::TreeUvMap);
                    }
                    let current = match kind {
                        MapKind::Weight => weight.as_deref() == Some(name.as_str()),
                        MapKind::Uv => current_uv.as_deref() == Some(name.as_str()),
                        _ => false,
                    };
                    row.selected = if current {
                        Selected::Primary
                    } else if panel.picked.contains(&(*kind, name.clone())) {
                        Selected::Yes
                    } else {
                        Selected::No
                    };
                    row.renamable = idle;
                    row.draggable = false;
                    row.tip = Some(format!("{} map {name}", kind.label()));
                    row.cells = vec![Cell::Empty];
                    row
                }
            })
            .collect();
        let mut editors = std::mem::take(&mut self.text_editors);
        let mut hooks = Hooks {
            app: self,
            entries: list.clone(),
        };
        let events = tree_list::show(
            ui,
            &spec(),
            &mut panel.tree,
            &rows,
            &mut hooks,
            &mut editors,
        );
        self.text_editors = editors;
        for event in events {
            self.vertex_maps_event(&mut panel, &list, event);
        }
        self.vertex_maps = panel;
    }

    pub(crate) fn vertex_maps_event(
        &mut self,
        panel: &mut VertexMapsPanel,
        list: &[Entry],
        event: TreeEvent<usize>,
    ) {
        match event {
            TreeEvent::Disclosure { key, .. } => {
                if let Some(Entry::Group(kind)) = list.get(key)
                    && !panel.closed.remove(kind)
                {
                    panel.closed.insert(*kind);
                }
            }
            TreeEvent::Click { key, how } => {
                let Some(Entry::Map(kind, name)) = list.get(key).cloned() else {
                    return;
                };
                let picked = (kind, name.clone());
                match how {
                    ClickHow::Toggle => {
                        if !panel.picked.contains(&picked) {
                            panel.picked.push(picked);
                        } else {
                            panel.picked.retain(|p| *p != picked);
                            return;
                        }
                    }
                    ClickHow::Range => {
                        if !panel.picked.contains(&picked) {
                            panel.picked.push(picked);
                        }
                    }
                    ClickHow::Only => panel.picked = vec![picked],
                }
                self.select_vertex_map(kind, &name);
            }
            // UIC-207: a double-click on a UV map opens the UV Editor on it.
            TreeEvent::DoubleClick(key) => {
                if let Some(Entry::Map(MapKind::Uv, name)) = list.get(key) {
                    self.select_vertex_map(MapKind::Uv, name);
                    self.open_uv_editor();
                }
            }
            TreeEvent::Rename { key, name } => {
                let Some(Entry::Map(kind, from)) = list.get(key).cloned() else {
                    return;
                };
                let name = name.trim();
                if name.is_empty() || name == from {
                    return;
                }
                let row = Row::VertexMap(kind, from);
                self.execute(&format!(
                    "operandi.statistics.rename row:{{{row}}} name:{{{name}}}"
                ));
            }
            _ => {}
        }
    }

    /// Makes a weight map the selected one, or a UV map the current one;
    /// other kinds have no editor-wide choice and are only picked.
    pub(crate) fn select_vertex_map(&mut self, kind: MapKind, name: &str) {
        match kind {
            MapKind::Weight => self.run(Command::SelectWeightMap(Some(name.to_owned()))),
            MapKind::Uv => self.run(Command::UvMap(UvMapEdit::Select(name.to_owned()))),
            _ => {}
        }
    }
}
