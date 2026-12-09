//! Explicit names for mesh and selection operations (#903).
use super::mesh_stack_editor::OpRef;
use crate::{Editor, Result};

#[derive(Clone, Copy, Debug)]
pub enum OpNameTarget {
    Mesh(OpRef),
    Selection(u64),
}

impl OpNameTarget {
    pub fn parse(value: &str) -> Result<Self> {
        if let Some(id) = value.strip_prefix("selop:") {
            return id
                .parse()
                .map(Self::Selection)
                .map_err(|_| "Invalid selection operation id".into());
        }
        OpRef::parse(value)
            .map(Self::Mesh)
            .ok_or_else(|| "Use item:op:<item>:<op> or item:selop:<id>".into())
    }
}

pub(super) fn unused_name(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.into();
    }
    (2..)
        .map(|n| format!("{base} {n}"))
        .find(|name| !taken(name))
        .expect("a suffix is free")
}

impl Editor {
    pub(crate) fn rename_operation(&mut self, target: OpNameTarget, name: &str) -> Result<()> {
        self.require_idle()?;
        let name = name.trim();
        if name.is_empty() || name.len() > 1024 {
            return Err("An operation name needs 1–1024 bytes".into());
        }
        match target {
            OpNameTarget::Mesh(op) => self.rename_mesh_operation(op, name),
            OpNameTarget::Selection(id) => self.rename_selection_operation(id, name),
        }
    }

    fn rename_mesh_operation(&mut self, target: OpRef, name: &str) -> Result<()> {
        let stack = self
            .scene
            .item(target.item)
            .and_then(|i| i.mesh_stack.as_ref())
            .ok_or("That mesh has no Mesh Stack")?;
        let at = stack
            .index_of(target.op)
            .ok_or("That mesh operation doesn't exist")?;
        let labels = super::mesh_stack::op_labels(&stack.ops);
        let unique = unused_name(name, |s| {
            labels.iter().enumerate().any(|(i, n)| i != at && n == s)
        });
        if labels[at] == unique {
            return Ok(());
        }
        let before = self.scene.clone();
        self.scene
            .item_mut(target.item)
            .expect("checked")
            .mesh_stack
            .as_mut()
            .expect("checked")
            .ops[at]
            .name = Some(unique);
        self.record("Rename Mesh Operation".into(), before);
        Ok(())
    }

    fn rename_selection_operation(&mut self, id: u64, name: &str) -> Result<()> {
        let items = &self.scene.selection_items;
        let item = items
            .get(id)
            .ok_or("That selection operation doesn't exist")?;
        let unique = unused_name(name, |s| {
            items.items.iter().any(|i| i.id != id && i.name == s)
        });
        if item.name == unique {
            return Ok(());
        }
        let before = self.scene.clone();
        self.scene
            .selection_items
            .get_mut(id)
            .expect("checked")
            .name = unique;
        self.record("Rename Selection Operation".into(), before);
        Ok(())
    }
}
