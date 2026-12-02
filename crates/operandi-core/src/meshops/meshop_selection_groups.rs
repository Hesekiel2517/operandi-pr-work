//! Selection groups (BEHAVIOR-MESHOP-SELECTIONS MSS-80..82): edits to a
//! group's own rows.
//!
//! A group is a selection item whose kind is [`SelKind::Group`]: an
//! ordered list of links, bottom first, carrying each row's Enable /
//! Invert / Blend / Convert like an op's Selection input. It resolves its
//! rows into one result (meshop_selection.rs `fold`), which blends into
//! the stack around it with the group row's own settings. A group can hold
//! groups and be shared (MSS-81); a link that would make a group hold
//! itself is refused. Its rows are edited here, through an op it shows
//! under, one undo step each.
use crate::Result;
use crate::mesh_stack_editor::{GROUP_LOOP, NESTED_GROUP_EDIT, OpRef, SelOpEdit};
use crate::meshop_selection::{SelKind, SelOp};
use crate::meshop_selection_items::SelLink;

const NOT_A_GROUP: &str = "That selection item isn't a group";
const MISSING_ROW: &str = "That row of the group doesn't exist";

impl crate::Editor {
    /// `edit` on group `group`'s rows (bottom = 0), shown under op `r`.
    /// Add makes a new item in the group; Link shares an existing one
    /// unless that would loop (MSS-81); Set changes a row's settings and
    /// its item's values; Remove takes out only the link (MSS-22).
    pub(crate) fn meshop_group_selop(
        &mut self,
        r: OpRef,
        group: u64,
        edit: SelOpEdit,
    ) -> Result<()> {
        self.require_idle()?;
        let i = self.op_index(r)?;
        let ops = self
            .stack_item(r.item)?
            .mesh_stack
            .as_ref()
            .expect("checked")
            .ops
            .clone();
        let items = &self.scene.selection_items;
        let rows = match items.get(group).map(|g| &g.kind) {
            Some(SelKind::Group { rows, .. }) => rows.clone(),
            _ => return Err(NOT_A_GROUP.into()),
        };
        let before = self.scene.clone();
        let (label, rows) = match edit {
            SelOpEdit::Add(s) => {
                crate::meshop_selection_items::check_on(&ops, i, &s.kind)?;
                let label = format!("Add {}", s.kind.label());
                let id = self.scene.selection_items.add(s.kind.clone().stored());
                let mut rows = rows;
                rows.push(SelLink::with_settings(id, &s));
                (label, rows)
            }
            SelOpEdit::Link(id) => {
                let shared = items.get(id).ok_or("That selection item doesn't exist")?;
                crate::meshop_selection_items::check_on(&ops, i, &shared.kind)?;
                let label = format!("Link {}", shared.name);
                let mut rows = rows;
                rows.push(SelLink::with_settings(id, &SelOp::new(shared.kind.clone())));
                if items.would_loop(group, &rows) {
                    return Err(GROUP_LOOP.into());
                }
                (label, rows)
            }
            SelOpEdit::Set(n, s) => {
                crate::meshop_selection_items::check_on(&ops, i, &s.kind)?;
                let link = rows.get(n).ok_or(MISSING_ROW)?;
                if link.view(items).as_ref() == Some(&s) {
                    return Ok(());
                }
                if let SelKind::Group { rows: inner, .. } = &s.kind
                    && (link.item == group || items.would_loop(link.item, inner))
                {
                    return Err(GROUP_LOOP.into());
                }
                let id = link.item;
                if let Some(item) = self.scene.selection_items.get_mut(id) {
                    item.kind = s.kind.clone().stored();
                }
                let mut rows = rows;
                rows[n] = SelLink::with_settings(id, &s);
                ("Selection Operation Values".into(), rows)
            }
            SelOpEdit::Remove(n) => {
                let mut rows = rows;
                if n >= rows.len() {
                    return Err(MISSING_ROW.into());
                }
                rows.remove(n);
                ("Remove Selection Operation".into(), rows)
            }
            SelOpEdit::Move(n, to) => {
                let mut rows = rows;
                if n >= rows.len() || to >= rows.len() {
                    return Err(MISSING_ROW.into());
                }
                if n == to {
                    return Ok(());
                }
                let s = rows.remove(n);
                rows.insert(to, s);
                ("Reorder Selection Operations".into(), rows)
            }
            SelOpEdit::InGroup(..)
            | SelOpEdit::Group(..)
            | SelOpEdit::Ungroup(..)
            | SelOpEdit::Transfer { .. } => return Err(NESTED_GROUP_EDIT.into()),
        };
        if let Some(stored) = self.scene.selection_items.group_rows_mut(group) {
            *stored = rows;
        }
        self.record(label, before);
        Ok(())
    }
}
