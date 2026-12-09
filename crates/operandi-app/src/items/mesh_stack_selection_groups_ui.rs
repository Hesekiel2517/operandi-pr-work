//! Selection groups in the Mesh Stack list (BEHAVIOR-MESHOP-SELECTIONS
//! MSS-80..82; core in meshop_selection_groups.rs).
//!
//! A group row (added from New > Selection Group in the Add browser, or
//! shared from Existing) has a disclosure arrow, open by default. Its rows
//! show under it, top to bottom as they stack, then its own dimmed
//! (Add Selection) row (MSS-82). A group's row has the same eye, tab and
//! settings as any selection row: its rows fold into one result first,
//! then it blends in. Picking a row inside a group brings up the tab of the
//! op's row that holds the group, with that row's settings and values in a
//! **Group Row** section. Rows drag to reorder inside their own group.
//!
//! Grouping existing rows, and dragging rows into or out of a group, are
//! in mesh_stack_group_rows_ui.rs (MSS-Q11).
use crate::mesh_stack_ui::OpKey;
use crate::tree_list::{DropAt, TreeEvent, TreeRow};
use crate::*;
use operandi_core::mesh_stack_editor::{OpRef, OpRow, SelOpEdit};
use operandi_core::meshop_selection::SelKind;
use operandi_core::meshop_selection_items::{MAX_GROUP_DEPTH, SelLink};

/// The rows of selection group `id`, when it is one.
fn group_links(scene: &operandi_core::Scene, id: u64) -> Option<&[SelLink]> {
    match &scene.selection_items.get(id)?.kind {
        SelKind::Group { rows, .. } => Some(rows),
        _ => None,
    }
}

fn contains_group(scene: &operandi_core::Scene, root: u64, group: u64) -> bool {
    if root == group {
        return true;
    }
    if group_links(scene, root).is_none() {
        return false;
    }
    let mut reached = std::collections::BTreeSet::new();
    scene.selection_items.reach(root, &mut reached);
    reached.contains(&group)
}

impl Operandi {
    /// The rows inside group `id` under op `r` at `depth`, when it is an
    /// open group (MSS-82): its rows top to bottom, each open group's own
    /// rows under it, then its (Add Selection) row.
    pub(crate) fn group_rows(
        &self,
        r: OpRef,
        id: u64,
        depth: usize,
        selected: Option<(u64, usize)>,
        rows: &mut Vec<TreeRow<OpKey>>,
    ) {
        let scene = &self.editor.scene;
        let Some(links) = group_links(scene, id) else {
            return;
        };
        // MSS-81: deeper rows are left out, as evaluation leaves them out.
        if self.mesh_stack_toggled.closed_groups.contains(&id) || depth > MAX_GROUP_DEPTH + 2 {
            return;
        }
        for (n, link) in links.iter().enumerate().rev() {
            let name = scene
                .selection_items
                .get(link.item)
                .map_or_else(|| "(missing selection)".to_owned(), |i| i.name.clone());
            let picked = selected == Some((id, n));
            let child_selected =
                selected.filter(|&(group, _)| contains_group(scene, link.item, group));
            let key = OpKey::GroupSel(r.item, r.op, id, n);
            let mut row = self.link_row(key, depth, name, link, picked);
            row.ancestor_highlight = !picked && child_selected.is_some();
            rows.push(row);
            self.group_rows(r, link.item, depth + 1, child_selected, rows);
        }
        let mut add = TreeRow::new(
            OpKey::AddGroupSel(r.item, r.op, id),
            depth,
            crate::mesh_stack_selection_ui::ADD_SELECTION_ROW,
            2,
        );
        add.style.dimmed = true;
        add.fixed = true;
        add.tip = Some("Add a selection to this group: a new one, or one to share".into());
        rows.push(add);
    }

    /// Runs `edit` on group `group`'s rows through op `op`, then picks the
    /// group's new top row.
    pub(crate) fn add_to_group(&mut self, op: OpRef, group: u64, edit: SelOpEdit) {
        self.run(Command::MeshOpSelOp {
            op,
            edit: SelOpEdit::InGroup(group, Box::new(edit)),
        });
        if let Some(n) = group_links(&self.editor.scene, group).and_then(|l| l.len().checked_sub(1))
        {
            self.pick_group_row(op, group, n);
        }
    }

    /// Selects op `op` and row `n` of group `group`, on the tab of the
    /// op's row that holds the group.
    pub(crate) fn pick_group_row(&mut self, op: OpRef, group: u64, n: usize) {
        let scene = &self.editor.scene;
        let top = self.stack_op_selection(op).and_then(|links| {
            links
                .iter()
                .position(|l| contains_group(scene, l.item, group))
        });
        let Some(top) = top else {
            return;
        };
        self.pick_op_selection(op, top);
        self.mesh_stack_toggled.group_row = Some((group, n));
    }

    /// Op `op`'s selection rows.
    fn stack_op_selection(&self, op: OpRef) -> Option<Vec<SelLink>> {
        let s = self.editor.scene.item(op.item)?.mesh_stack.as_ref()?;
        Some(s.ops.get(s.index_of(op.op)?)?.selection.clone())
    }

    /// Row `n` of group `group` as a selection op.
    fn group_row_view(
        &self,
        group: u64,
        n: usize,
    ) -> Option<operandi_core::meshop_selection::SelOp> {
        let scene = &self.editor.scene;
        group_links(scene, group)?
            .get(n)?
            .view(&scene.selection_items)
    }

    /// Takes row `n` out of group `group` (its item stays, MSS-22).
    pub(crate) fn remove_group_row(&mut self, op: OpRef, group: u64, n: usize) {
        self.run(Command::MeshOpSelOp {
            op,
            edit: SelOpEdit::InGroup(group, Box::new(SelOpEdit::Remove(n))),
        });
        if self.mesh_stack_toggled.group_row == Some((group, n)) {
            self.mesh_stack_toggled.group_row = None;
        }
    }

    /// The list events for group rows and group arrows; `true` when
    /// `event` was one.
    pub(crate) fn selection_group_event(
        &mut self,
        ui: &egui::Ui,
        event: &TreeEvent<OpKey>,
    ) -> bool {
        match *event {
            TreeEvent::Click {
                key: OpKey::GroupSel(item, op, group, n),
                ..
            } => self.pick_group_row(OpRef { item, op }, group, n),
            TreeEvent::Click {
                key: OpKey::AddGroupSel(item, op, group),
                ..
            } => {
                let at = ui
                    .ctx()
                    .pointer_latest_pos()
                    .unwrap_or_else(|| ui.max_rect().center());
                self.run(Command::MeshOpSelect(Some(OpRow { item, op: Some(op) })));
                self.open_add_selection(
                    OpRef { item, op },
                    egui::Rect::from_center_size(at, egui::vec2(1., 1.)),
                );
                self.mesh_stack_toggled.add_in_group = Some(group);
            }
            TreeEvent::Disclosure {
                key: OpKey::Sel(item, op, n),
                ..
            } => {
                let id = self
                    .stack_op_selection(OpRef { item, op })
                    .and_then(|l| l.get(n).map(|l| l.item));
                self.flip_group(id);
            }
            TreeEvent::Disclosure {
                key: OpKey::GroupSel(_, _, group, n),
                ..
            } => {
                let id =
                    group_links(&self.editor.scene, group).and_then(|l| l.get(n).map(|l| l.item));
                self.flip_group(id);
            }
            TreeEvent::Toggle {
                key: OpKey::GroupSel(item, op, group, n),
                ..
            } => {
                if let Some(mut s) = self.group_row_view(group, n) {
                    s.enable = !s.enable;
                    self.run(Command::MeshOpSelOp {
                        op: OpRef { item, op },
                        edit: SelOpEdit::InGroup(group, Box::new(SelOpEdit::Set(n, s))),
                    });
                }
            }
            TreeEvent::Drop {
                ref keys, ref at, ..
            } if matches!(keys.as_slice(), [OpKey::GroupSel(..)]) => {
                self.drop_group_row(keys[0], *at);
            }
            _ => return false,
        }
        true
    }

    /// Opens or closes group `id`'s rows in the list.
    fn flip_group(&mut self, id: Option<u64>) {
        let Some(id) = id else {
            return;
        };
        let closed = &mut self.mesh_stack_toggled.closed_groups;
        if !closed.remove(&id) {
            closed.insert(id);
        }
    }

    /// A group row dropped among its own group's rows: reorders them (a
    /// drop on a row lands below it, as op rows do).
    fn drop_group_row(&mut self, key: OpKey, at: DropAt<OpKey>) {
        let OpKey::GroupSel(item, op, group, from) = key else {
            return;
        };
        let mine = |i: u64, o: u64, g: u64| (i, o, g) == (item, op, group);
        let target = match at {
            DropAt::Before(OpKey::GroupSel(i, o, g, m))
            | DropAt::On(OpKey::GroupSel(i, o, g, m))
                if mine(i, o, g) =>
            {
                Some(m + 1)
            }
            DropAt::After(OpKey::GroupSel(i, o, g, m)) if mine(i, o, g) => Some(m),
            _ => None,
        };
        let Some(mut to) = target else {
            return;
        };
        if to > from {
            to -= 1;
        }
        if to == from {
            return;
        }
        self.run(Command::MeshOpSelOp {
            op: OpRef { item, op },
            edit: SelOpEdit::InGroup(group, Box::new(SelOpEdit::Move(from, to))),
        });
        if self.mesh_stack_toggled.group_row == Some((group, from)) {
            self.mesh_stack_toggled.group_row = Some((group, to));
        }
    }

    /// The **Group Row** section on the tab of op `op`'s row whose item is
    /// `top`: the picked row inside it (at any depth), with its own
    /// settings and its item's values, edited through its group.
    pub(crate) fn group_row_section(&mut self, ui: &mut egui::Ui, op: OpRef, top: u64) {
        use crate::form::rows;
        let Some((group, n)) = self.mesh_stack_toggled.group_row else {
            return;
        };
        if !contains_group(&self.editor.scene, top, group) {
            return;
        }
        let Some(current) = self.group_row_view(group, n) else {
            return;
        };
        let stack = self
            .editor
            .scene
            .item(op.item)
            .and_then(|i| i.mesh_stack.as_ref());
        let Some((what, below)) = stack.and_then(|s| {
            let at = s.index_of(op.op)?;
            let what = s.ops[at]
                .kind
                .def()
                .map_or("polygons", |d| d.selection_element().plural());
            Some((what, s.ops[..at].to_vec()))
        }) else {
            return;
        };
        let active = self.editor.primitive_weights();
        let mut next = current.clone();
        let mut remove = false;
        rows::scope(ui, "mesh-op-group-row", |ui| {
            rows::section(ui, "Group Row", false, |ui| {
                rows::value(ui, "Type", current.kind.label());
                // UIC-113: the parent and child show the same field labels.
                // Give the child settings their own popup IDs.
                ui.push_id((op.item, op.op, group, n), |ui| {
                    crate::mesh_stack_selection_ui::row_settings(ui, &mut next);
                    crate::mesh_stack_selection_ui::selection_space_row(ui, &mut next);
                });
                crate::mesh_stack_ui::selop_kind_rows(
                    ui,
                    &mut next.kind,
                    what,
                    &below,
                    active.as_ref(),
                );
                remove = rows::button(ui, "Remove From Group")
                    .on_hover_text("Unlink this row from its group; nothing else changes")
                    .clicked();
            });
        });
        if remove {
            self.remove_group_row(op, group, n);
        } else if next != current && !self.run_space_change(op, Some(group), n, &current, &next) {
            self.run_folded(
                ui,
                op,
                SelOpEdit::InGroup(group, Box::new(SelOpEdit::Set(n, next))),
            );
        }
    }
}
