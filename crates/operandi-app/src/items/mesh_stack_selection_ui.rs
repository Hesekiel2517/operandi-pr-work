//! Selections in the Mesh Stack list (BEHAVIOR-MESHOP-SELECTIONS MSS-02,
//! MSS-03, MSS-20, MSS-21; core in meshop_selection_items.rs), laid out
//! like the op's Falloffs (mesh_stack_falloff_ui.rs).
//!
//! An op that takes a selection has a **Selection** row under it. Its
//! children are the linked selection rows, top to bottom as they stack (the
//! bottom one is evaluated first, MSS-11, as ops and falloffs are), then a
//! dimmed **(Add Selection)** row that opens the Add browser with New
//! selection types and the scene's Existing selection items (MSS-20).
//! Each row has its own eye (Enable, MSS-10); its Invert and Blend Mode and
//! its item's values are on its own Properties tab, after the op's tab
//! (MSS-03). Rows drag to reorder. A row whose item other ops use too says
//! "shared by N" (MSS-21).
use crate::mesh_stack_ui::OpKey;
use crate::tree_list::{Cell, DropAt, RowIcon, TreeRow};
use crate::unavailable::Gate;
use crate::*;
use operandi_core::mesh_stack_editor::{OpRef, OpRow, SelOpEdit};
use operandi_core::meshop_selection::{Blend, SelKind, SelOp};
use operandi_core::meshop_selection_items::SelLink;
use operandi_core::meshop_types::SelElement;

/// The Mesh Stack list's state for its ops' input rows.
#[derive(Default)]
pub(crate) struct StackInputs {
    /// Op rows whose Selection and Falloffs are shown the other way from
    /// the default (open when the op has a selection or a falloff, else
    /// closed), as (item, op).
    pub(crate) toggled: std::collections::HashSet<(u64, u64)>,
    /// The op the Add Selection browser adds to (MSS-20).
    pub(crate) add_selection_target: Option<OpRef>,
    /// The selection row picked in the list, as (op, row; bottom = 0),
    /// whose tab Properties shows (MSS-03).
    pub(crate) selection: Option<(OpRef, usize)>,
    /// Meshes whose Stack Helpers row is open in the Items list (MSS-51;
    /// mesh_stack_helpers_ui.rs).
    pub(crate) open_helpers: std::collections::HashSet<u64>,
}

/// The Add browser for an op's Selection input.
pub(crate) const ADD_SELECTION: &str = "add-selection";
/// The Selection slot row's name (MSS-02).
pub(crate) const SELECTION_SLOT: &str = "Selection";
/// The row that opens the Add browser.
pub(crate) const ADD_SELECTION_ROW: &str = "(Add Selection)";
/// Why a row's Invert and Blend Mode are greyed while it's off (UIC-92).
const ROW_OFF: &str = "Turn Enable on to use this selection row";

/// The Add browser's contents (MSS-20): a New entry per selection type and
/// the scene's selection items under Existing. Ids are `new:<label>` and
/// `existing:<item id>`. Every type fits every op: a rule picks in its own
/// kind and hands it over in the op's (MSS-04).
pub(crate) fn selection_catalog(scene: &operandi_core::Scene) -> crate::add_browser::Catalog {
    let icon = Some(crate::icons::Icon::TagSelectionSet);
    let mut entries: Vec<crate::add_browser::Entry> = SelKind::menu()
        .into_iter()
        .map(|(label, _)| crate::add_browser::Entry {
            id: format!("new:{label}"),
            label: label.into(),
            folder: vec!["New".into()],
            icon,
        })
        .collect();
    entries.extend(
        scene
            .selection_items
            .items
            .iter()
            .map(|i| crate::add_browser::Entry {
                id: format!("existing:{}", i.id),
                label: i.name.clone(),
                folder: vec!["Existing".into()],
                icon,
            }),
    );
    crate::add_browser::Catalog {
        roots: vec!["New".into(), "Existing".into()],
        entries,
        plain: false,
    }
}

/// The edit an Add browser pick makes.
pub(crate) fn picked_selection(id: &str) -> Option<SelOpEdit> {
    if let Some(label) = id.strip_prefix("new:") {
        let (_, kind) = SelKind::menu().into_iter().find(|(l, _)| *l == label)?;
        return Some(SelOpEdit::Add(SelOp::new(kind)));
    }
    Some(SelOpEdit::Link(id.strip_prefix("existing:")?.parse().ok()?))
}

/// A row's tooltip summary: "Add", "Subtract, inverted", "Off: skipped".
fn row_summary(link: &SelLink) -> String {
    if !link.enable {
        return "Off: skipped".into();
    }
    let mut out = link.blend.label().to_owned();
    if link.invert {
        out.push_str(", inverted");
    }
    if let Some(from) = link.convert {
        out.push_str(&format!(", from {}", from.plural()));
    }
    out
}

/// `op`'s rows as (tab name, row), bottom first. A tab is named after its
/// selection item; an item linked twice gets "(2)" on its second tab.
fn tab_names(scene: &operandi_core::Scene, op: &operandi_core::mesh_stack::MeshOp) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for link in &op.selection {
        let base = scene
            .selection_items
            .get(link.item)
            .map_or_else(|| "(missing selection)".to_owned(), |i| i.name.clone());
        let mut name = base.clone();
        let mut n = 2;
        while out.contains(&name) {
            name = format!("{base} ({n})");
            n += 1;
        }
        out.push(name);
    }
    out
}

impl Operandi {
    /// The op `r` of the scene, when it exists.
    fn stack_op(&self, r: OpRef) -> Option<&operandi_core::mesh_stack::MeshOp> {
        let s = self.editor.scene.item(r.item)?.mesh_stack.as_ref()?;
        s.ops.get(s.index_of(r.op)?)
    }

    /// The selected op's selection tabs (MSS-03), as (tab name, row).
    pub(crate) fn op_selection_tabs(&self) -> Vec<(String, usize)> {
        let Some((item, op)) = self.selected_mesh_op() else {
            return Vec::new();
        };
        let Some(op) = self.stack_op(OpRef { item: item.id, op }) else {
            return Vec::new();
        };
        tab_names(&self.editor.scene, op)
            .into_iter()
            .enumerate()
            .map(|(n, name)| (name, n))
            .collect()
    }

    /// Adds the Selection rows under op `op` of mesh `item` (MSS-02).
    pub(crate) fn selection_slot_rows(
        &self,
        item: u64,
        op: &operandi_core::mesh_stack::MeshOp,
        rows: &mut Vec<TreeRow<OpKey>>,
    ) {
        let icon = RowIcon::Icon(crate::icons::Icon::TagSelectionSet);
        let mut slot = TreeRow::new(OpKey::SelSlot(item, op.id), 1, SELECTION_SLOT, 2);
        slot.icon = icon;
        slot.fixed = true;
        slot.tip = Some(
            "The selections this operation works on, stacked: the bottom one starts from \
             nothing and each one above blends in. None (or all off) = the whole mesh. Drag a \
             selection to reorder"
                .into(),
        );
        rows.push(slot);
        let scene = &self.editor.scene;
        let names = tab_names(scene, op);
        let r = OpRef { item, op: op.id };
        let row_picked = self.editor.meshop_row
            == Some(OpRow {
                item,
                op: Some(op.id),
            });
        // Top to bottom as they stack: the last row is evaluated first.
        for (n, link) in op.selection.iter().enumerate().rev() {
            let users = scene.selection_item_users(link.item).len();
            // MSS-21: a small note on a shared item's row.
            let name = if users > 1 {
                format!("{} · shared by {users}", names[n])
            } else {
                names[n].clone()
            };
            let mut row = TreeRow::new(OpKey::Sel(item, op.id, n), 2, name, 2);
            row.icon = icon;
            row.fixed = true;
            row.draggable = true;
            // MSS-10: the row's Enable, as an op row's eye (UIC-01).
            row.cells[0] = Cell::Toggle {
                on: link.enable,
                tip: "On or off · off skips this selection".into(),
                dimmed: false,
            };
            row.style.dimmed = !link.enable;
            row.selected = if row_picked && self.mesh_stack_toggled.selection == Some((r, n)) {
                tree_list::Selected::Primary
            } else {
                tree_list::Selected::No
            };
            let summary = row_summary(link);
            row.tip = Some(if users > 1 {
                format!("{summary} · Shared: {users} operations use this selection")
            } else {
                format!("{summary} · Its settings are on its own tab in Properties")
            });
            rows.push(row);
        }
        let mut add = TreeRow::new(OpKey::AddSel(item, op.id), 2, ADD_SELECTION_ROW, 2);
        add.style.dimmed = true;
        add.fixed = true;
        add.tip =
            Some("Add a selection on top: a new one, or one already in the scene to share".into());
        rows.push(add);
    }

    /// Whether an op row shows its inputs (Selection and Falloffs): open
    /// when it has a selection or a falloff, closed otherwise (so a long
    /// stack stays short), until its disclosure arrow is clicked. `None`
    /// for ops with neither input.
    pub(crate) fn op_inputs_open(
        &self,
        item: u64,
        op: &operandi_core::mesh_stack::MeshOp,
    ) -> Option<bool> {
        let falloff = operandi_core::meshop_tool_chain::takes_falloff(op.kind.type_id());
        let selection = op.kind.takes_selection();
        (falloff || selection).then(|| {
            let filled = !op.falloffs.is_empty() || !op.selection.is_empty();
            filled != self.mesh_stack_toggled.toggled.contains(&(item, op.id))
        })
    }

    /// Opens the Add Selection browser for `op` at `rect`.
    pub(crate) fn open_add_selection(&mut self, op: OpRef, rect: egui::Rect) {
        self.mesh_stack_toggled.add_selection_target = Some(op);
        let entry = self
            .add_browsers
            .entry(ADD_SELECTION)
            .or_insert_with(|| (Default::default(), egui::Rect::NOTHING));
        entry.0.open = true;
        entry.1 = rect;
    }

    /// The Add Selection browser while it's open; runs what was picked and
    /// brings the new top row's tab up.
    pub(crate) fn add_selection_browser(&mut self, ctx: &egui::Context) {
        let catalog = selection_catalog(&self.editor.scene);
        if let Some(id) = self.show_add_browser(ctx, ADD_SELECTION, "Add Selection", catalog)
            && let Some(op) = self.mesh_stack_toggled.add_selection_target
            && let Some(edit) = picked_selection(&id)
        {
            self.run(Command::MeshOpSelOp { op, edit });
            if let Some(n) = self
                .stack_op(op)
                .and_then(|o| o.selection.len().checked_sub(1))
            {
                self.pick_op_selection(op, n);
            }
        }
    }

    /// Selects op `op` with its selection row `n`'s tab in front.
    pub(crate) fn pick_op_selection(&mut self, op: OpRef, n: usize) {
        self.run(Command::MeshOpSelect(Some(OpRow {
            item: op.item,
            op: Some(op.op),
        })));
        self.mesh_stack_toggled.selection = Some((op, n));
        self.mesh_stack_falloff = None;
        if let Some((name, _)) = self.op_selection_tabs().into_iter().find(|(_, m)| *m == n) {
            self.properties_tab = name;
        }
    }

    /// A selection row's eye: flips its Enable.
    pub(crate) fn toggle_selection_row(&mut self, op: OpRef, n: usize) {
        let items = &self.editor.scene.selection_items;
        let Some(mut s) = self
            .stack_op(op)
            .and_then(|o| o.selection.get(n))
            .and_then(|l| l.view(items))
        else {
            return;
        };
        s.enable = !s.enable;
        self.run(Command::MeshOpSelOp {
            op,
            edit: SelOpEdit::Set(n, s),
        });
    }

    /// Takes selection row `n` out of `op` (the item stays, MSS-22).
    pub(crate) fn remove_selection_row(&mut self, op: OpRef, n: usize) {
        self.run(Command::MeshOpSelOp {
            op,
            edit: SelOpEdit::Remove(n),
        });
        if self
            .mesh_stack_toggled
            .selection
            .is_some_and(|(o, _)| o == op)
        {
            self.mesh_stack_toggled.selection = None;
        }
    }

    /// A selection row dropped among its own op's rows: reorders them.
    /// Rows show top = last evaluated; selection rows are fixed, so a drop
    /// on one lands below it, and one on the Selection row goes to the top.
    pub(crate) fn drop_selection_row(&mut self, keys: &[OpKey], at: DropAt<OpKey>) {
        let [OpKey::Sel(item, op, from)] = *keys else {
            return;
        };
        let r = OpRef { item, op };
        let Some(count) = self.stack_op(r).map(|o| o.selection.len()) else {
            return;
        };
        let mine = |i: u64, o: u64| (i, o) == (item, op);
        let target = match at {
            DropAt::After(OpKey::SelSlot(i, o)) | DropAt::On(OpKey::SelSlot(i, o))
                if mine(i, o) =>
            {
                Some(count)
            }
            DropAt::Before(OpKey::Sel(i, o, m)) | DropAt::On(OpKey::Sel(i, o, m)) if mine(i, o) => {
                Some(m + 1)
            }
            DropAt::After(OpKey::Sel(i, o, m)) if mine(i, o) => Some(m),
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
            op: r,
            edit: SelOpEdit::Move(from, to),
        });
        if self.mesh_stack_toggled.selection == Some((r, from)) {
            self.mesh_stack_toggled.selection = Some((r, to));
        }
    }

    /// The op tab's list of its selection rows (MSS-03): one button per
    /// row, top to bottom as in the list, that brings its tab up, and Add
    /// Selection. Returns the row picked and where Add Selection was
    /// clicked.
    pub(crate) fn op_selection_list(
        &self,
        ui: &mut egui::Ui,
        op: &operandi_core::mesh_stack::MeshOp,
    ) -> (Option<usize>, Option<egui::Rect>) {
        use crate::form::rows;
        let names = tab_names(&self.editor.scene, op);
        let mut picked = None;
        for (n, link) in op.selection.iter().enumerate().rev() {
            let label = format!("{} ({})", names[n], row_summary(link));
            if rows::button(ui, &label)
                .on_hover_text("Show this selection's settings on its own tab")
                .clicked()
            {
                picked = Some(n);
            }
        }
        let b = rows::button(ui, "Add Selection…").on_hover_text(
            "Add a selection on top: a new one, or one already in the scene to share",
        );
        (picked, b.clicked().then_some(b.rect))
    }

    /// Selection row `n` of `op`'s tab (MSS-03): the row's own Enable,
    /// Invert and Blend Mode (MSS-10, MSS-14), then its selection item's
    /// values, shared by every op that links it (MSS-21).
    pub(crate) fn selection_row_tab(&mut self, ui: &mut egui::Ui, op: OpRef, n: usize) {
        use crate::form::rows;
        let scene = &self.editor.scene;
        let Some(stack) = scene.item(op.item).and_then(|i| i.mesh_stack.as_ref()) else {
            return;
        };
        let Some(index) = stack.index_of(op.op) else {
            return;
        };
        let the_op = &stack.ops[index];
        let Some(link) = the_op.selection.get(n) else {
            rows::note(ui, "This selection row is gone.");
            return;
        };
        let Some(current) = link.view(&scene.selection_items) else {
            rows::note(ui, "This row's selection item is gone.");
            if rows::button(ui, "Remove Selection").clicked() {
                self.remove_selection_row(op, n);
            }
            return;
        };
        let what = the_op
            .kind
            .def()
            .map_or("polygons", |d| d.selection_element().plural());
        let below = stack.ops[..index].to_vec();
        let users = scene.selection_item_users(link.item).len();
        let name = scene
            .selection_items
            .get(link.item)
            .map_or_else(String::new, |i| i.name.clone());
        let active = self.editor.primitive_weights();
        let mut next = current.clone();
        let mut remove = false;
        rows::scope(ui, "mesh-op-selection-row", |ui| {
            rows::section(ui, "Selection Row", false, |ui| {
                row_settings(ui, &mut next);
                remove = rows::button(ui, "Remove Selection")
                    .on_hover_text("Unlink this selection; nothing else changes")
                    .clicked();
            });
            rows::section(ui, "Selection", false, |ui| {
                rows::value(ui, "Selection", &name);
                rows::value(ui, "Type", current.kind.label());
                crate::mesh_stack_ui::selop_kind_rows(
                    ui,
                    &mut next.kind,
                    what,
                    &below,
                    active.as_ref(),
                );
                rows::value(
                    ui,
                    "Used By",
                    &match users {
                        0 | 1 => "This operation".to_owned(),
                        n => format!("{n} operations: a change here changes them all"),
                    },
                );
            });
        });
        if remove {
            self.remove_selection_row(op, n);
        } else if next != current {
            // One undo step per drag (SAFE-13), as the op's own fields.
            let dragging = ui.input(|i| i.pointer.any_down());
            let gesture = match self.mesh_stack_gesture {
                Some(g) if dragging => g,
                _ => crate::colour_field::next_gesture(),
            };
            self.mesh_stack_gesture = dragging.then_some(gesture);
            let previous = self.editor.history.undo_fold.replace(gesture);
            self.run(Command::MeshOpSelOp {
                op,
                edit: SelOpEdit::Set(n, next),
            });
            self.editor.history.undo_fold = previous;
        }
    }
}

/// A selection row's own settings (MSS-10, MSS-14): Enable, then Invert
/// and Blend Mode, greyed in place with their reason while it's off
/// (UIC-92/117).
fn row_settings(ui: &mut egui::Ui, s: &mut SelOp) {
    use crate::form::rows;
    rows::check_d(
        ui,
        "Enable",
        &mut s.enable,
        true,
        "Use this selection in this operation; off skips it (the eye in the list)",
    );
    let off = crate::unavailable::unless(s.enable, ROW_OFF);
    let default_blend = s.kind.default_blend();
    ui.gated_ui(off, |ui| {
        rows::check_d(
            ui,
            "Invert",
            &mut s.invert,
            false,
            "Pick what it doesn't, in this operation only",
        );
        let blends: Vec<(Blend, &str)> = Blend::ALL.iter().map(|b| (*b, b.label())).collect();
        rows::choice_d(
            ui,
            "Blend Mode",
            &mut s.blend,
            &default_blend,
            &blends,
            "How it combines with the selections below it: Override uses only this one, Add \
             joins, Subtract takes out, Multiply keeps the overlap",
        );
        // MSS-70: picks in another kind, handed over in the op's.
        let kinds = [
            (None, "(none)"),
            (Some(SelElement::Polygon), "Polygons"),
            (Some(SelElement::Edge), "Edges"),
            (Some(SelElement::Point), "Points"),
        ];
        rows::choice_d(
            ui,
            "Convert From",
            &mut s.convert,
            &None,
            &kinds,
            "Pick in another kind, then convert to this operation's: an edge counts when one \
             of its polygons is picked, a polygon when one of its edges is, a point when it is \
             on a picked polygon or edge. Points convert to the edges and polygons they fully \
             cover",
        );
    });
}
