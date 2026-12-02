//! Grouping rows in place (BEHAVIOR-MESHOP-SELECTIONS MSS-80..82): the
//! layer-style edits on an op's Selection and Falloffs rows.
//!
//! A "list" is either an op's own rows (`None`) or a group's rows
//! (`Some(group)`), bottom first. Three edits work on any list:
//!
//! - **Group**: picked rows of one list become a new group, which takes
//!   the place of the lowest of them. They keep their order and their own
//!   settings inside it. The group row takes the lowest picked row's
//!   Blend Mode, so a run of rows whose lowest one is Override or Add
//!   gives the same result as before (provisional, MSS-Q11).
//! - **Ungroup**: a group row is replaced, in place, by the group's rows
//!   with their settings. The group row's own Enable / Invert / Blend are
//!   dropped. The group item stays in the scene, as a removed row's item
//!   does (MSS-22).
//! - **Transfer**: picked rows of one list move, in order, into another
//!   list of the same op (into or out of a group, or within one list).
//!   A group can't end up holding itself (MSS-81).
//!
//! Each is one undo step.
use crate::Result;
use crate::mesh_stack_editor::{GROUP_LOOP, OpRef, SelOpEdit};
use crate::meshop_selection::SelKind;
use crate::meshop_selection_items::SelLink;
use crate::meshop_tool_chain::{ChainLink, FalloffEdit};

const NOT_A_GROUP: &str = "That row isn't a group";
const MISSING_ROW: &str = "That row doesn't exist";
const NO_ROWS: &str = "Pick at least one row";
const BAD_PLACE: &str = "That place isn't in the list";
const LEGACY: &str = "That row is from an older scene: change any of its settings first";
const FALLOFF_TWICE: &str = "That falloff is already in the list it would move to";
const NOT_IN_LIST: &str = "That falloff isn't in this list";

/// `picked` sorted, without repeats, each a row of a list of `len`.
fn checked(picked: &[usize], len: usize) -> Result<Vec<usize>> {
    let mut picked = picked.to_vec();
    picked.sort_unstable();
    picked.dedup();
    if picked.is_empty() {
        return Err(NO_ROWS.into());
    }
    if picked.last().is_some_and(|&n| n >= len) {
        return Err(MISSING_ROW.into());
    }
    Ok(picked)
}

/// Takes rows `picked` (sorted, distinct) out of `rows`, in their order.
fn take<T>(rows: &mut Vec<T>, picked: &[usize]) -> Vec<T> {
    let mut taken: Vec<T> = picked.iter().rev().map(|&n| rows.remove(n)).collect();
    taken.reverse();
    taken
}

/// Moves `picked` rows of one list to before row `at` of the same list
/// (counted before the move). `None` when nothing would change.
fn reorder<T: Clone + PartialEq>(
    rows: &[T],
    picked: &[usize],
    at: usize,
) -> Result<Option<Vec<T>>> {
    if at > rows.len() {
        return Err(BAD_PLACE.into());
    }
    let mut out = rows.to_vec();
    let taken = take(&mut out, picked);
    let at = at - picked.iter().filter(|&&n| n < at).count();
    out.splice(at..at, taken);
    Ok((out != rows).then_some(out))
}

impl SelOpEdit {
    /// Whether this edit groups, ungroups or moves rows between lists.
    pub(crate) fn moves_rows(&self) -> bool {
        matches!(
            self,
            SelOpEdit::Group(..) | SelOpEdit::Ungroup(..) | SelOpEdit::Transfer { .. }
        )
    }
}

impl crate::Editor {
    /// The selection rows of op `r` (`list` `None`) or of group `list`.
    fn sel_list(&self, r: OpRef, list: Option<u64>) -> Result<Vec<SelLink>> {
        let i = self.op_index(r)?;
        let op = &self
            .stack_item(r.item)?
            .mesh_stack
            .as_ref()
            .expect("checked")
            .ops[i];
        if !op.kind.takes_selection() {
            return Err(format!("{} has no Selection input", op.kind.label()));
        }
        match list {
            None => Ok(op.selection.clone()),
            Some(g) => match self.scene.selection_items.get(g).map(|i| &i.kind) {
                Some(SelKind::Group { rows, .. }) => Ok(rows.clone()),
                _ => Err(NOT_A_GROUP.into()),
            },
        }
    }

    /// Stores `rows` as the selection rows of op `r` or of group `list`.
    fn put_sel_list(&mut self, r: OpRef, list: Option<u64>, rows: Vec<SelLink>) {
        let slot = match list {
            None => self
                .scene
                .item_mut(r.item)
                .and_then(|i| i.mesh_stack.as_mut())
                .and_then(|s| s.ops.iter_mut().find(|o| o.id == r.op))
                .map(|o| &mut o.selection),
            Some(g) => self.scene.selection_items.group_rows_mut(g),
        };
        if let Some(slot) = slot {
            *slot = rows;
        }
    }

    /// SelOpEdit::Group, Ungroup and Transfer on op `r`'s selection rows.
    pub(crate) fn meshop_sel_rows(&mut self, r: OpRef, edit: SelOpEdit) -> Result<()> {
        self.require_idle()?;
        let before = self.scene.clone();
        let label = match edit {
            SelOpEdit::Group(list, picked) => {
                let mut rows = self.sel_list(r, list)?;
                let picked = checked(&picked, rows.len())?;
                if picked.iter().any(|&n| rows[n].legacy.is_some()) {
                    return Err(LEGACY.into());
                }
                let taken = take(&mut rows, &picked);
                let blend = taken[0].blend;
                let kind = SelKind::Group {
                    rows: taken,
                    resolved: Vec::new(),
                };
                let id = self.scene.selection_items.add(kind.stored());
                let mut link = SelLink::new(id);
                link.blend = blend;
                rows.insert(picked[0], link);
                self.put_sel_list(r, list, rows);
                "Group Selections"
            }
            SelOpEdit::Ungroup(list, n) => {
                let mut rows = self.sel_list(r, list)?;
                let id = rows.get(n).ok_or(MISSING_ROW)?.item;
                let inner = match self.scene.selection_items.get(id).map(|i| &i.kind) {
                    Some(SelKind::Group { rows, .. }) => rows.clone(),
                    _ => return Err(NOT_A_GROUP.into()),
                };
                rows.splice(n..=n, inner);
                self.put_sel_list(r, list, rows);
                "Ungroup Selections"
            }
            SelOpEdit::Transfer {
                from,
                rows: picked,
                to,
                at,
            } => {
                let mut src = self.sel_list(r, from)?;
                let picked = checked(&picked, src.len())?;
                if from == to {
                    let Some(rows) = reorder(&src, &picked, at)? else {
                        return Ok(());
                    };
                    self.put_sel_list(r, from, rows);
                } else {
                    let mut dst = self.sel_list(r, to)?;
                    if at > dst.len() {
                        return Err(BAD_PLACE.into());
                    }
                    let taken = take(&mut src, &picked);
                    if let Some(g) = to
                        && self.scene.selection_items.would_loop(g, &taken)
                    {
                        return Err(GROUP_LOOP.into());
                    }
                    dst.splice(at..at, taken);
                    self.put_sel_list(r, from, src);
                    self.put_sel_list(r, to, dst);
                }
                "Move Selections"
            }
            _ => return Err("Not a row move".into()),
        };
        self.record(label.into(), before);
        Ok(())
    }

    /// The falloff rows of op `op` (`group` `None`) or of falloff group
    /// `group`.
    fn falloff_list(&mut self, op: OpRef, group: Option<u64>) -> Result<Vec<ChainLink>> {
        let chain = self.chain_mut(op)?.clone();
        match group {
            None => Ok(chain),
            Some(g) => Ok(self
                .scene
                .falloff_group(g)
                .ok_or("That item isn't a falloff group")?
                .to_vec()),
        }
    }

    /// Stores `rows` as the falloff rows of op `op` or of group `group`.
    fn put_falloff_list(&mut self, op: OpRef, group: Option<u64>, rows: Vec<ChainLink>) {
        let slot = match group {
            None => self.chain_mut(op).ok(),
            Some(g) => self
                .scene
                .item_mut(g)
                .and_then(|i| i.falloff.as_mut())
                .and_then(|f| f.group.as_mut()),
        };
        if let Some(slot) = slot {
            *slot = rows;
        }
    }

    /// FalloffEdit::Group, Ungroup and Transfer.
    pub(crate) fn meshop_falloff_rows(&mut self, edit: FalloffEdit) -> Result<()> {
        self.require_idle()?;
        let before = self.scene.clone();
        let index = |rows: &[ChainLink], falloffs: &[u64]| -> Result<Vec<usize>> {
            let at = falloffs
                .iter()
                .map(|f| rows.iter().position(|l| l.falloff == *f).ok_or(NOT_IN_LIST))
                .collect::<std::result::Result<Vec<_>, _>>()?;
            checked(&at, rows.len())
        };
        let label = match edit {
            FalloffEdit::Group {
                op,
                group,
                falloffs,
            } => {
                let mut rows = self.falloff_list(op, group)?;
                let picked = index(&rows, &falloffs)?;
                let taken = take(&mut rows, &picked);
                let blend = taken[0].blend;
                let id = self.new_falloff_group(op)?;
                self.put_falloff_list(op, Some(id), taken);
                rows.insert(picked[0], ChainLink::with_blend(id, blend));
                self.put_falloff_list(op, group, rows);
                "Group Falloffs"
            }
            FalloffEdit::Ungroup { op, group, falloff } => {
                let mut rows = self.falloff_list(op, group)?;
                let n = index(&rows, &[falloff])?[0];
                let inner = self
                    .scene
                    .falloff_group(falloff)
                    .ok_or(NOT_A_GROUP)?
                    .to_vec();
                if inner
                    .iter()
                    .any(|l| rows.iter().any(|r| r.falloff == l.falloff))
                {
                    return Err(FALLOFF_TWICE.into());
                }
                rows.splice(n..=n, inner);
                self.put_falloff_list(op, group, rows);
                "Ungroup Falloffs"
            }
            FalloffEdit::Transfer {
                op,
                from,
                falloffs,
                to,
                position,
            } => {
                let mut src = self.falloff_list(op, from)?;
                let picked = index(&src, &falloffs)?;
                if from == to {
                    let Some(rows) = reorder(&src, &picked, position)? else {
                        return Ok(());
                    };
                    self.put_falloff_list(op, from, rows);
                } else {
                    let mut dst = self.falloff_list(op, to)?;
                    if position > dst.len() {
                        return Err(BAD_PLACE.into());
                    }
                    let taken = take(&mut src, &picked);
                    if taken
                        .iter()
                        .any(|l| dst.iter().any(|d| d.falloff == l.falloff))
                    {
                        return Err(FALLOFF_TWICE.into());
                    }
                    if let Some(g) = to
                        && taken
                            .iter()
                            .any(|l| self.scene.falloff_would_loop(g, l.falloff))
                    {
                        return Err(crate::meshops::meshop_falloff_groups::LOOP.into());
                    }
                    dst.splice(position..position, taken);
                    self.put_falloff_list(op, from, src);
                    self.put_falloff_list(op, to, dst);
                }
                "Move Falloffs"
            }
            _ => return Err("Not a row move".into()),
        };
        self.record(label.into(), before);
        Ok(())
    }
}
