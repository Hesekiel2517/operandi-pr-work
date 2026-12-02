//! Falloff groups in the Mesh Stack list (BEHAVIOR-MESHOP-SELECTIONS
//! MSS-80..82; core in meshop_falloff_groups.rs), laid out like selection
//! groups (mesh_stack_selection_groups_ui.rs).
//!
//! New > Falloff Group in Add Falloff adds one. Its row has a disclosure
//! arrow, open by default; under it are its rows, top to bottom as they
//! stack, and its own dimmed (Add Falloff) row. A group's row has the
//! same eye and Falloff Row settings as any falloff row: its rows blend
//! into one weight first, then it blends in. Picking a row inside a group
//! brings up the tab of the op's falloff that holds the group, with a
//! **Group Row** section for it. Rows drag to reorder inside their group.
//!
//! Provisional (MSS-Q10): dragging rows into or out of a group isn't
//! built yet.
use crate::mesh_stack_ui::OpKey;
use crate::tree_list::{Cell, DropAt, RowIcon, TreeEvent, TreeRow};
use crate::*;
use operandi_core::mesh_stack_editor::{OpRef, OpRow};
use operandi_core::meshop_tool_chain::{
    ChainLink, FalloffBlend, FalloffEdit, MAX_FALLOFF_GROUP_DEPTH,
};

/// The Add Falloff browser's id for a new group.
pub(crate) const NEW_GROUP_ID: &str = "new:group";

impl Operandi {
    /// The rows inside falloff group `id` under op `r` at `depth`, when it
    /// is an open group: its rows top to bottom, each open group's rows
    /// under it, then its (Add Falloff) row.
    pub(crate) fn falloff_group_rows(
        &self,
        r: OpRef,
        id: u64,
        depth: usize,
        rows: &mut Vec<TreeRow<OpKey>>,
    ) {
        let scene = &self.editor.scene;
        let Some(links) = scene.falloff_group(id) else {
            return;
        };
        if self.mesh_stack_toggled.closed_falloff_groups.contains(&id)
            || depth > MAX_FALLOFF_GROUP_DEPTH + 2
        {
            return;
        }
        let op_picked = self.editor.meshop_row
            == Some(OpRow {
                item: r.item,
                op: Some(r.op),
            });
        for link in links.iter().rev() {
            let key = OpKey::GroupFalloff(r.item, r.op, id, link.falloff);
            let picked =
                op_picked && self.mesh_stack_toggled.falloff_group_row == Some((id, link.falloff));
            rows.push(self.falloff_link_row(key, depth, link, picked));
            self.falloff_group_rows(r, link.falloff, depth + 1, rows);
        }
        let mut add = TreeRow::new(
            OpKey::AddGroupFalloff(r.item, r.op, id),
            depth,
            crate::mesh_stack_falloff_ui::ADD_TOOL_CHAIN,
            2,
        );
        add.style.dimmed = true;
        add.fixed = true;
        add.tip = Some("Add a falloff to this group: a new one, or one to share".into());
        rows.push(add);
    }

    /// One falloff row (an op's or a group's): its eye is the row's
    /// Enable (F-2, UIC-01); a group's row has a disclosure arrow.
    pub(crate) fn falloff_link_row(
        &self,
        key: OpKey,
        depth: usize,
        link: &ChainLink,
        picked: bool,
    ) -> TreeRow<OpKey> {
        let scene = &self.editor.scene;
        let name = scene
            .item(link.falloff)
            .filter(|i| i.is_falloff())
            .map_or_else(|| "(missing falloff)".to_owned(), |i| i.name.clone());
        let group = scene.falloff_group(link.falloff).is_some();
        let mut row = TreeRow::new(key, depth, name, 2);
        row.icon = RowIcon::Icon(if group {
            crate::icons::Icon::TreeGroup
        } else {
            crate::icons::Icon::Falloff
        });
        row.disclosure = group.then(|| {
            !self
                .mesh_stack_toggled
                .closed_falloff_groups
                .contains(&link.falloff)
        });
        row.fixed = true;
        row.draggable = true;
        row.cells[0] = Cell::Toggle {
            on: link.enable,
            tip: "On or off · off skips this falloff".into(),
            dimmed: false,
        };
        row.style.dimmed = !link.enable;
        row.selected = if picked {
            tree_list::Selected::Primary
        } else {
            tree_list::Selected::No
        };
        row
    }

    /// Selects op `op` and falloff `falloff` inside group `group`, on the
    /// tab of the op's falloff that holds the group.
    pub(crate) fn pick_group_falloff(&mut self, op: OpRef, group: u64, falloff: u64) {
        let scene = &self.editor.scene;
        let top = scene
            .item(op.item)
            .and_then(|i| i.mesh_stack.as_ref())
            .and_then(|s| s.index_of(op.op).map(|n| s.ops[n].falloffs.clone()))
            .and_then(|links| {
                links.into_iter().map(|l| l.falloff).find(|&f| {
                    let mut reached = std::collections::BTreeSet::new();
                    scene.falloff_reach(f, &mut reached);
                    reached.contains(&group)
                })
            });
        let Some(top) = top else {
            return;
        };
        self.pick_op_falloff(op, top);
        self.mesh_stack_toggled.falloff_group_row = Some((group, falloff));
    }

    /// Runs `edit` on group `group`'s rows, through op `op`.
    fn run_in_falloff_group(&mut self, op: OpRef, group: u64, edit: FalloffEdit) {
        self.run(Command::MeshOpFalloff(Box::new(FalloffEdit::InGroup {
            op,
            group,
            edit: Box::new(edit),
        })));
    }

    /// The Add Falloff browser's pick, into group `group`; the new row is
    /// then picked.
    pub(crate) fn add_to_falloff_group(&mut self, op: OpRef, group: u64, edit: FalloffEdit) {
        self.run_in_falloff_group(op, group, edit);
        if let Some(f) = self
            .editor
            .scene
            .falloff_group(group)
            .and_then(|l| l.last())
            .map(|l| l.falloff)
        {
            self.pick_group_falloff(op, group, f);
        }
    }

    /// Takes `falloff` out of group `group` (the item stays).
    pub(crate) fn remove_group_falloff(&mut self, op: OpRef, group: u64, falloff: u64) {
        self.run_in_falloff_group(op, group, FalloffEdit::Unlink { op, falloff });
        if self.mesh_stack_toggled.falloff_group_row == Some((group, falloff)) {
            self.mesh_stack_toggled.falloff_group_row = None;
        }
    }

    /// The list events for falloff group rows and arrows; `true` when
    /// `event` was one.
    pub(crate) fn falloff_group_event(&mut self, ui: &egui::Ui, event: &TreeEvent<OpKey>) -> bool {
        match *event {
            TreeEvent::Click {
                key: OpKey::GroupFalloff(item, op, group, falloff),
                ..
            } => self.pick_group_falloff(OpRef { item, op }, group, falloff),
            TreeEvent::Click {
                key: OpKey::AddGroupFalloff(item, op, group),
                ..
            } => {
                let at = ui
                    .ctx()
                    .pointer_latest_pos()
                    .unwrap_or_else(|| ui.max_rect().center());
                self.run(Command::MeshOpSelect(Some(OpRow { item, op: Some(op) })));
                self.open_add_falloff(
                    OpRef { item, op },
                    egui::Rect::from_center_size(at, egui::vec2(1., 1.)),
                );
                self.mesh_stack_toggled.add_falloff_in_group = Some(group);
            }
            TreeEvent::Disclosure {
                key: OpKey::Falloff(_, _, falloff) | OpKey::GroupFalloff(_, _, _, falloff),
                ..
            } => {
                let closed = &mut self.mesh_stack_toggled.closed_falloff_groups;
                if !closed.remove(&falloff) {
                    closed.insert(falloff);
                }
            }
            TreeEvent::Toggle {
                key: OpKey::GroupFalloff(item, op, group, falloff),
                ..
            } => {
                let on = self
                    .editor
                    .scene
                    .falloff_group(group)
                    .and_then(|l| l.iter().find(|l| l.falloff == falloff))
                    .is_some_and(|l| l.enable);
                let op = OpRef { item, op };
                let edit = FalloffEdit::SetRow {
                    op,
                    falloff,
                    enable: Some(!on),
                    invert: None,
                    blend: None,
                };
                self.run_in_falloff_group(op, group, edit);
            }
            TreeEvent::Drop {
                ref keys, ref at, ..
            } if matches!(keys.as_slice(), [OpKey::GroupFalloff(..)]) => {
                self.drop_group_falloff(keys[0], *at);
            }
            _ => return false,
        }
        true
    }

    /// A group row dropped among its own group's rows: reorders them (a
    /// drop on a row lands below it).
    fn drop_group_falloff(&mut self, key: OpKey, at: DropAt<OpKey>) {
        let OpKey::GroupFalloff(item, op, group, falloff) = key else {
            return;
        };
        let Some(links) = self.editor.scene.falloff_group(group) else {
            return;
        };
        let index = |f: u64| links.iter().position(|l| l.falloff == f);
        let Some(from) = index(falloff) else {
            return;
        };
        let mine = |i: u64, o: u64, g: u64| (i, o, g) == (item, op, group);
        let target = match at {
            DropAt::Before(OpKey::GroupFalloff(i, o, g, f))
            | DropAt::On(OpKey::GroupFalloff(i, o, g, f))
                if mine(i, o, g) =>
            {
                index(f).map(|m| m + 1)
            }
            DropAt::After(OpKey::GroupFalloff(i, o, g, f)) if mine(i, o, g) => index(f),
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
        let op = OpRef { item, op };
        let edit = FalloffEdit::Move {
            op,
            falloff,
            position: to,
        };
        self.run_in_falloff_group(op, group, edit);
    }

    /// The **Group Row** section on the tab of op `op`'s falloff `top`:
    /// the picked row inside it (at any depth), with its own Enable,
    /// Invert and Blend, and a button to remove it. Its falloff's values
    /// are on its own falloff item (Select Falloff Item).
    pub(crate) fn falloff_group_row_section(&mut self, ui: &mut egui::Ui, op: OpRef, top: u64) {
        use crate::form::rows;
        let Some((group, falloff)) = self.mesh_stack_toggled.falloff_group_row else {
            return;
        };
        let scene = &self.editor.scene;
        let mut reached = std::collections::BTreeSet::new();
        scene.falloff_reach(top, &mut reached);
        let Some(link) = reached
            .contains(&group)
            .then(|| scene.falloff_group(group))
            .flatten()
            .and_then(|l| l.iter().find(|l| l.falloff == falloff))
            .copied()
        else {
            return;
        };
        let name = scene
            .item(falloff)
            .map_or_else(String::new, |i| i.name.clone());
        let (mut enable, mut invert, mut blend) = (link.enable, link.invert, link.blend);
        let mut remove = false;
        let mut select = false;
        rows::scope(ui, "mesh-op-falloff-group-row", |ui| {
            rows::section(ui, "Group Row", false, |ui| {
                rows::value(ui, "Falloff", &name);
                rows::check_d(ui, "Enable", &mut enable, true, "Use this row in its group");
                rows::check_d(ui, "Invert", &mut invert, false, "Use 1 minus its weight");
                let options: Vec<(FalloffBlend, &str)> =
                    FalloffBlend::ALL.map(|b| (b, b.label())).to_vec();
                rows::choice_d(
                    ui,
                    "Blend",
                    &mut blend,
                    &FalloffBlend::Add,
                    &options,
                    "How this row combines with the rows below it in its group",
                );
                remove = rows::button(ui, "Remove From Group")
                    .on_hover_text("Unlink this row from its group; the falloff item stays")
                    .clicked();
                select = rows::button(ui, "Select Falloff Item")
                    .on_hover_text("Select the falloff item to see and change its values")
                    .clicked();
            });
        });
        if remove {
            self.remove_group_falloff(op, group, falloff);
        } else if (enable, invert, blend) != (link.enable, link.invert, link.blend) {
            let edit = FalloffEdit::SetRow {
                op,
                falloff,
                enable: (enable != link.enable).then_some(enable),
                invert: (invert != link.invert).then_some(invert),
                blend: (blend != link.blend).then_some(blend),
            };
            self.run_in_falloff_group(op, group, edit);
        }
        if select {
            self.run(Command::SelectItem(Some(falloff)));
        }
    }
}
