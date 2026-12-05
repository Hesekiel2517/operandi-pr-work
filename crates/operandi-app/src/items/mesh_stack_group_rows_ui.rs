//! Grouping rows in the Mesh Stack list, the layer-panel way
//! (BEHAVIOR-MESHOP-SELECTIONS MSS-80..82; core in meshop_group_rows.rs).
//!
//! - **Several rows:** Ctrl+click adds or removes a selection or falloff
//!   row (UIC-32), Shift+click picks the range from the last clicked row
//!   (UIC-31). Picks stay in one list: the op's own Selection rows, its
//!   Falloffs rows, or one group's rows. A pick in another list starts
//!   over.
//! - **Group / Ungroup** in a row's right-click menu (UIC-144): Group puts
//!   the picked rows (or just that row) into a new group where they were;
//!   Ungroup, on a group row, puts its rows back in its place.
//! - **Drag:** dropping rows on a group row puts them into it, on top;
//!   dropping them on a row or the (Add …) row of another list moves them
//!   there (UIC-143). A group can't go into itself.
use crate::mesh_stack_ui::OpKey;
use crate::tree_list::{ClickHow, DropAt, Selected, TreeEvent, TreeRow};
use crate::*;
use operandi_core::mesh_stack_editor::{OpRef, SelOpEdit};
use operandi_core::meshop_selection::SelKind;
use operandi_core::meshop_tool_chain::FalloffEdit;

/// What Ctrl+G over the Mesh Stack says with no row picked.
const NOTHING_TO_GROUP: &str = "Pick selection or falloff rows in the Mesh Stack first";

/// A row of one of an op's lists: `list` is `None` for the op's own rows,
/// else the group whose rows it is in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ListRow {
    /// Selection row `n` (bottom = 0).
    Sel {
        op: OpRef,
        list: Option<u64>,
        n: usize,
    },
    /// The row of falloff `falloff`.
    Falloff {
        op: OpRef,
        list: Option<u64>,
        falloff: u64,
    },
}

impl ListRow {
    /// The list row a Mesh Stack key names, if any.
    pub(crate) fn of(key: OpKey) -> Option<ListRow> {
        let op = |item, op| OpRef { item, op };
        Some(match key {
            OpKey::Sel(i, o, n) => ListRow::Sel {
                op: op(i, o),
                list: None,
                n,
            },
            OpKey::GroupSel(i, o, g, n) => ListRow::Sel {
                op: op(i, o),
                list: Some(g),
                n,
            },
            OpKey::Falloff(i, o, falloff) => ListRow::Falloff {
                op: op(i, o),
                list: None,
                falloff,
            },
            OpKey::GroupFalloff(i, o, g, falloff) => ListRow::Falloff {
                op: op(i, o),
                list: Some(g),
                falloff,
            },
            _ => return None,
        })
    }
    /// Whether `other` is in the same list.
    fn same_list(&self, other: &ListRow) -> bool {
        match (self, other) {
            (ListRow::Sel { op, list, .. }, ListRow::Sel { op: o, list: l, .. })
            | (ListRow::Falloff { op, list, .. }, ListRow::Falloff { op: o, list: l, .. }) => {
                (op, list) == (o, l)
            }
            _ => false,
        }
    }
}

impl Operandi {
    /// Op `op`'s selection rows (`list` `None`) or group `list`'s.
    fn sel_links(
        &self,
        op: OpRef,
        list: Option<u64>,
    ) -> Vec<operandi_core::meshop_selection_items::SelLink> {
        let scene = &self.editor.scene;
        match list {
            None => scene
                .item(op.item)
                .and_then(|i| i.mesh_stack.as_ref())
                .and_then(|s| s.ops.get(s.index_of(op.op)?))
                .map(|o| o.selection.clone())
                .unwrap_or_default(),
            Some(g) => match scene.selection_items.get(g).map(|i| &i.kind) {
                Some(SelKind::Group { rows, .. }) => rows.clone(),
                _ => Vec::new(),
            },
        }
    }

    /// Op `op`'s falloffs, bottom first (`list` `None`), or group `list`'s.
    fn falloff_ids(&self, op: OpRef, list: Option<u64>) -> Vec<u64> {
        let scene = &self.editor.scene;
        let links = match list {
            None => scene
                .item(op.item)
                .and_then(|i| i.mesh_stack.as_ref())
                .and_then(|s| s.ops.get(s.index_of(op.op)?))
                .map(|o| o.falloffs.clone())
                .unwrap_or_default(),
            Some(g) => scene
                .falloff_group(g)
                .map(<[_]>::to_vec)
                .unwrap_or_default(),
        };
        links.into_iter().map(|l| l.falloff).collect()
    }

    /// The group a list row holds, when it is a group row.
    fn row_group(&self, row: ListRow) -> Option<u64> {
        match row {
            ListRow::Sel { op, list, n } => {
                let id = self.sel_links(op, list).get(n)?.item;
                let kind = &self.editor.scene.selection_items.get(id)?.kind;
                matches!(kind, SelKind::Group { .. }).then_some(id)
            }
            ListRow::Falloff { falloff, .. } => {
                self.editor.scene.falloff_group(falloff).map(|_| falloff)
            }
        }
    }

    /// The keys of `rows` that are group rows (for the Ungroup menu item).
    pub(crate) fn group_row_keys(&self, rows: &[TreeRow<OpKey>]) -> Vec<OpKey> {
        rows.iter()
            .map(|r| r.key)
            .filter(|&k| ListRow::of(k).and_then(|r| self.row_group(r)).is_some())
            .collect()
    }

    /// Ctrl+click and Shift+click on list rows (UIC-31, UIC-32); a plain
    /// click starts the picks over. `true` when the event was handled.
    pub(crate) fn row_pick_event(&mut self, event: &TreeEvent<OpKey>) -> bool {
        let TreeEvent::Click { key, how } = *event else {
            return false;
        };
        let state = &mut self.mesh_stack_toggled;
        let Some(row) = ListRow::of(key) else {
            state.rows_picked.clear();
            state.rows_anchor = None;
            return false;
        };
        // MSS-94: Ctrl+click on a selection row of the picked op picks
        // both.
        if let (ClickHow::Toggle, ListRow::Sel { op, list: None, n }) = (how, row)
            && state.rows_picked.len() < 2
            && self.editor.meshop_row
                == Some(operandi_core::mesh_stack_editor::OpRow {
                    item: op.item,
                    op: Some(op.op),
                })
        {
            let state = &mut self.mesh_stack_toggled;
            state.rows_picked = vec![key];
            state.rows_anchor = Some(key);
            self.pick_op_selection_with(op, n, true);
            return true;
        }
        let state = &mut self.mesh_stack_toggled;
        let anchor = state.rows_anchor.and_then(ListRow::of);
        let same = anchor.is_some_and(|a| a.same_list(&row))
            && state
                .rows_picked
                .first()
                .and_then(|&k| ListRow::of(k))
                .is_some_and(|p| p.same_list(&row));
        match how {
            ClickHow::Only => {
                state.rows_picked = vec![key];
                state.rows_anchor = Some(key);
                return false;
            }
            ClickHow::Toggle if same => {
                if let Some(at) = state.rows_picked.iter().position(|&k| k == key) {
                    state.rows_picked.remove(at);
                } else {
                    state.rows_picked.push(key);
                }
            }
            ClickHow::Range if same => {
                let from = state.rows_anchor.expect("same list");
                let order: Vec<OpKey> = self
                    .mesh_stack_tree
                    .rects
                    .iter()
                    .map(|(k, _)| *k)
                    .filter(|&k| ListRow::of(k).is_some_and(|r| r.same_list(&row)))
                    .collect();
                let (a, b) = (
                    order.iter().position(|&k| k == from),
                    order.iter().position(|&k| k == key),
                );
                if let (Some(a), Some(b)) = (a, b) {
                    self.mesh_stack_toggled.rows_picked = order[a.min(b)..=a.max(b)].to_vec();
                }
            }
            _ => state.rows_picked = vec![key],
        }
        self.mesh_stack_toggled.rows_anchor = Some(key);
        self.pick_list_row(row);
        true
    }

    /// Picks `row` as a plain click does, so its tab shows.
    fn pick_list_row(&mut self, row: ListRow) {
        match row {
            ListRow::Sel { op, list: None, n } => self.pick_op_selection(op, n),
            ListRow::Sel {
                op,
                list: Some(g),
                n,
            } => self.pick_group_row(op, g, n),
            ListRow::Falloff {
                op,
                list: None,
                falloff,
            } => self.pick_op_falloff(op, falloff),
            ListRow::Falloff {
                op,
                list: Some(g),
                falloff,
            } => self.pick_group_falloff(op, g, falloff),
        }
    }

    /// Shows the rows picked with Ctrl / Shift as selected (UIC-33).
    pub(crate) fn mark_picked_rows(&self, rows: &mut [TreeRow<OpKey>]) {
        let picked = &self.mesh_stack_toggled.rows_picked;
        if picked.len() < 2 {
            return;
        }
        for row in rows.iter_mut() {
            if row.selected == Selected::No && picked.contains(&row.key) {
                row.selected = Selected::Yes;
            }
        }
    }

    /// The rows Group acts on from `key`'s menu: the picked rows of its
    /// list when `key` is one of them, else just `key`.
    fn rows_for(&self, key: OpKey) -> Vec<ListRow> {
        let Some(row) = ListRow::of(key) else {
            return Vec::new();
        };
        let picked = &self.mesh_stack_toggled.rows_picked;
        if !picked.contains(&key) {
            return vec![row];
        }
        picked
            .iter()
            .filter_map(|&k| ListRow::of(k))
            .filter(|r| r.same_list(&row))
            .collect()
    }

    /// The key that groups rows over the Mesh Stack panel, as menus show
    /// it, from the input map (UIC: shortcuts come from the map).
    pub(crate) fn group_rows_key(&self) -> Option<String> {
        use crate::input_devices::keymap::{GROUP_STACK_ROWS, Panel};
        self.global_keys
            .extras
            .iter()
            .find(|b| b.command == GROUP_STACK_ROWS && b.scope.panel == Panel::MeshStack)
            .map(|b| crate::input_devices::menu_chord_text::chord_text(&b.chord))
    }

    /// Ctrl+G over the Mesh Stack panel (MSS-Q11, provisional): the
    /// picked rows of one list become a group, as the row menu's Group.
    pub(crate) fn group_picked_stack_rows(&mut self) {
        let first = self
            .mesh_stack_toggled
            .rows_picked
            .iter()
            .copied()
            .find(|&k| ListRow::of(k).is_some());
        match first {
            Some(key) => self.group_list_rows(key),
            None => self.status = NOTHING_TO_GROUP.into(),
        }
    }

    /// Group (row menu): the rows of `key`'s list picked with it become a
    /// new group in their place, which is then picked.
    pub(crate) fn group_list_rows(&mut self, key: OpKey) {
        let rows = self.rows_for(key);
        match rows.first().copied() {
            Some(ListRow::Sel { op, list, .. }) => {
                let ns: Vec<usize> = rows
                    .iter()
                    .filter_map(|r| match r {
                        ListRow::Sel { n, .. } => Some(*n),
                        ListRow::Falloff { .. } => None,
                    })
                    .collect();
                let low = ns.iter().copied().min().unwrap_or(0);
                self.run(Command::MeshOpSelOp {
                    op,
                    edit: SelOpEdit::Group(list, ns),
                });
                self.pick_list_row(ListRow::Sel { op, list, n: low });
            }
            Some(ListRow::Falloff { op, list, .. }) => {
                let falloffs: Vec<u64> = rows
                    .iter()
                    .filter_map(|r| match r {
                        ListRow::Falloff { falloff, .. } => Some(*falloff),
                        ListRow::Sel { .. } => None,
                    })
                    .collect();
                let ids = self.falloff_ids(op, list);
                let low = ids.iter().position(|f| falloffs.contains(f)).unwrap_or(0);
                self.run(Command::MeshOpFalloff(Box::new(FalloffEdit::Group {
                    op,
                    group: list,
                    falloffs,
                })));
                if let Some(&falloff) = self.falloff_ids(op, list).get(low) {
                    self.pick_list_row(ListRow::Falloff { op, list, falloff });
                }
            }
            None => {}
        }
        self.mesh_stack_toggled.rows_picked.clear();
    }

    /// Ungroup (row menu on a group row): its rows go back in its place.
    pub(crate) fn ungroup_list_row(&mut self, key: OpKey) {
        match ListRow::of(key) {
            Some(ListRow::Sel { op, list, n }) => self.run(Command::MeshOpSelOp {
                op,
                edit: SelOpEdit::Ungroup(list, n),
            }),
            Some(ListRow::Falloff { op, list, falloff }) => {
                self.run(Command::MeshOpFalloff(Box::new(FalloffEdit::Ungroup {
                    op,
                    group: list,
                    falloff,
                })));
            }
            None => return,
        }
        self.mesh_stack_toggled.rows_picked.clear();
        self.mesh_stack_toggled.group_row = None;
        self.mesh_stack_toggled.falloff_group_row = None;
    }

    /// Where rows of `src`'s kind dropped `at` go: (list, before which
    /// row), or `None` when not into a list of the same op. A drop on a
    /// group row goes into it, on top (UIC-143); one on another row lands
    /// just above it, as reordering does; one on a list's slot or (Add …)
    /// row goes on top of that list.
    fn drop_place(&self, src: ListRow, at: DropAt<OpKey>) -> Option<(Option<u64>, usize)> {
        let (item, op) = match src {
            ListRow::Sel { op, .. } | ListRow::Falloff { op, .. } => (op.item, op.op),
        };
        let r = OpRef { item, op };
        let (key, on) = match at {
            DropAt::On(k) => (k, true),
            DropAt::Before(k) => (k, false),
            DropAt::After(k) => (k, false),
            DropAt::End => return None,
        };
        let after = matches!(at, DropAt::After(_));
        let sel = matches!(src, ListRow::Sel { .. });
        let top = |list| {
            let len = if sel {
                self.sel_links(r, list).len()
            } else {
                self.falloff_ids(r, list).len()
            };
            Some((list, len))
        };
        match key {
            OpKey::SelSlot(i, o) | OpKey::AddSel(i, o) if sel && (i, o) == (item, op) => top(None),
            OpKey::Chain(i, o) | OpKey::AddFalloff(i, o) if !sel && (i, o) == (item, op) => {
                top(None)
            }
            OpKey::AddGroupSel(i, o, g) if sel && (i, o) == (item, op) => top(Some(g)),
            OpKey::AddGroupFalloff(i, o, g) if !sel && (i, o) == (item, op) => top(Some(g)),
            _ => {
                let row = ListRow::of(key)?;
                let mine = match row {
                    ListRow::Sel { op, .. } => sel && op == r,
                    ListRow::Falloff { op, .. } => !sel && op == r,
                };
                if !mine {
                    return None;
                }
                if on && let Some(g) = self.row_group(row) {
                    return top(Some(g));
                }
                let (list, n) = match row {
                    ListRow::Sel { list, n, .. } => (list, n),
                    ListRow::Falloff { list, falloff, .. } => (
                        list,
                        self.falloff_ids(r, list)
                            .iter()
                            .position(|&f| f == falloff)?,
                    ),
                };
                Some((list, if after { n } else { n + 1 }))
            }
        }
    }

    /// Rows dropped into a group, out of one, or several at once
    /// (Transfer). A single row reordered in its own list is left to the
    /// list's reorder. `true` when handled.
    pub(crate) fn rows_drop_event(&mut self, event: &TreeEvent<OpKey>) -> bool {
        let TreeEvent::Drop { keys, at, .. } = event else {
            return false;
        };
        // An op row picked along with its row comes along; it's ignored.
        let rows: Vec<ListRow> = keys.iter().filter_map(|&k| ListRow::of(k)).collect();
        let Some(&first) = rows.first() else {
            return false;
        };
        if !rows.iter().all(|r| r.same_list(&first)) {
            return true;
        }
        let Some((to, place)) = self.drop_place(first, *at) else {
            return false;
        };
        let (from, op) = match first {
            ListRow::Sel { op, list, .. } | ListRow::Falloff { op, list, .. } => (list, op),
        };
        let into_group = matches!(at, DropAt::On(k) if ListRow::of(*k).and_then(|r| self.row_group(r)).is_some());
        if keys.len() == 1 && to == from && !into_group {
            return false;
        }
        match first {
            ListRow::Sel { .. } => {
                let ns = rows
                    .iter()
                    .filter_map(|r| match r {
                        ListRow::Sel { n, .. } => Some(*n),
                        ListRow::Falloff { .. } => None,
                    })
                    .collect();
                self.run(Command::MeshOpSelOp {
                    op,
                    edit: SelOpEdit::Transfer {
                        from,
                        rows: ns,
                        to,
                        at: place,
                    },
                });
                self.mesh_stack_toggled.group_row = None;
                self.mesh_stack_toggled.selection = None;
            }
            ListRow::Falloff { .. } => {
                let falloffs = rows
                    .iter()
                    .filter_map(|r| match r {
                        ListRow::Falloff { falloff, .. } => Some(*falloff),
                        ListRow::Sel { .. } => None,
                    })
                    .collect();
                self.run(Command::MeshOpFalloff(Box::new(FalloffEdit::Transfer {
                    op,
                    from,
                    falloffs,
                    to,
                    position: place,
                })));
                self.mesh_stack_toggled.falloff_group_row = None;
            }
        }
        self.mesh_stack_toggled.rows_picked.clear();
        true
    }
}

/// The Group / Ungroup items of a list row's right-click menu; returns
/// what was picked.
pub(crate) fn group_menu(
    ui: &mut egui::Ui,
    key: OpKey,
    groups: &[OpKey],
    shortcut: Option<&str>,
) -> Option<GroupPick> {
    ui.separator();
    let mut picked = None;
    let group = match shortcut {
        Some(keys) => egui::Button::new("Group").shortcut_text(keys),
        None => egui::Button::new("Group"),
    };
    if ui
        .add(group)
        .on_hover_text(
            "Put this row, and the rows picked with it (Ctrl+click), into a new group in \
             their place",
        )
        .clicked()
    {
        picked = Some(GroupPick::Group(key));
    }
    if groups.contains(&key)
        && ui
            .button("Ungroup")
            .on_hover_text(
                "Put this group's rows back in its place; the group row's own settings go",
            )
            .clicked()
    {
        picked = Some(GroupPick::Ungroup(key));
    }
    if picked.is_some() {
        ui.close();
    }
    picked
}

/// A Group / Ungroup pick from a row menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum GroupPick {
    Group(OpKey),
    Ungroup(OpKey),
}
