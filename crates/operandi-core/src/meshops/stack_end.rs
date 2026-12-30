//! Where a Mesh Stack ends (node graph spec page 05, NG-467a; Sylvain,
//! 2026-12-29). The stack's `mesh` output can be wired from any node of
//! the chain: the steps past it keep their order, their settings and their
//! wires, but aren't evaluated ([`MeshOp::live`]). Wiring the last one
//! turns them all on again.
//!
//! Each step says whether it's past the end (`MeshOp::past_end`), so the
//! evaluation needs nothing else. The marked steps are always the last ones
//! of the chain: moving, adding and plugging in a step keep it so.

use crate::mesh_stack::{MeshOp, MeshStack};
use crate::mesh_stack_editor::OpRef;
use crate::{Command, Editor, Result, Scene};

/// Whether a stack ends before its last step (scene-features/stack_end.feature).
pub(crate) fn has_stack_end(scene: &Scene) -> bool {
    let mut stacks = scene.items.iter().filter_map(|i| i.mesh_stack.as_ref());
    stacks.any(|s| s.ops.iter().any(|o| o.past_end))
}

impl MeshStack {
    /// The step the stack ends at: its last one that isn't past the end.
    /// `None`: Base Mesh.
    pub fn end(&self) -> Option<u64> {
        let mut on = self.ops.iter().rev().filter(|o| !o.unplugged);
        on.find(|o| !o.past_end).map(|o| o.id)
    }

    /// Whether a step put at `at` comes after one past the end.
    pub(crate) fn past_at(&self, at: usize) -> bool {
        let mut below = self.ops[..at.min(self.ops.len())].iter().rev();
        below.find(|o| !o.unplugged).is_some_and(|o| o.past_end)
    }

    /// Where a step added on top goes: after every step, or right after
    /// the end when some are past it.
    pub(crate) fn top(&self) -> usize {
        match self.ops.iter().position(|o| !o.unplugged && o.past_end) {
            Some(first) => first,
            None => self.ops.len(),
        }
    }

    /// Adds `op` on top of the steps that run.
    pub(crate) fn push_on_top(&mut self, op: MeshOp) {
        let at = self.top();
        self.ops.insert(at, op);
    }

    /// Turns the step at `at` on or off with its eye. Turning on one past
    /// the end moves the end to it, so it runs. Whether anything changed.
    pub(crate) fn set_eye(&mut self, at: usize, on: bool) -> bool {
        let op = &mut self.ops[at];
        let mut changed = op.enabled != on;
        op.enabled = on;
        if on && op.past_end && !op.unplugged {
            let id = op.id;
            changed |= self.set_end(Some(id));
        }
        changed
    }

    /// The first step up to `at` that baking there would lose: past the
    /// end, it doesn't run, so nothing of it would be in the baked mesh.
    pub(crate) fn lost_by_freezing(&self, at: usize) -> Option<&MeshOp> {
        let mut baked = self.ops[..=at].iter();
        baked.find(|o| o.past_end && !o.unplugged)
    }

    /// Ends the stack at step `op` (`None`: at Base Mesh). Whether anything
    /// changed.
    pub(crate) fn set_end(&mut self, op: Option<u64>) -> bool {
        let mut past = op.is_none();
        let mut changed = false;
        for o in self.ops.iter_mut().filter(|o| !o.unplugged) {
            changed |= o.past_end != past;
            o.past_end = past;
            past |= Some(o.id) == op;
        }
        changed
    }

    /// Moves the step at `from` to `to`: it runs or not as the steps around
    /// its new place, and the others stay as they were.
    pub(crate) fn move_op(&mut self, from: usize, to: usize) {
        let mut op = self.ops.remove(from);
        if op.unplugged {
            self.ops.insert(to, op);
            return;
        }
        let above = self.ops[to..].iter().find(|o| !o.unplugged);
        // Between the last step that runs and the first that doesn't, it
        // stays as it was.
        if self.past_at(to) {
            op.past_end = true;
        } else if above.is_some_and(|o| !o.past_end) {
            op.past_end = false;
        }
        self.ops.insert(to, op);
    }
}

/// `operandi.meshStack.end item:<id> step:<op id or base>`.
pub(crate) fn end_command(a: &serde_json::Map<String, serde_json::Value>) -> Result<Command> {
    let item = a.get("item").and_then(|v| match v {
        serde_json::Value::String(t) => t.trim().parse().ok(),
        v => v.as_u64(),
    });
    let item = item.ok_or("item is required")?;
    let step = match a.get("step") {
        Some(serde_json::Value::String(t)) => t.trim().to_owned(),
        Some(v) => v.to_string(),
        None => return Err("step is required: a step's id, or base".into()),
    };
    let op = match step.strip_prefix("op:").unwrap_or(&step) {
        "base" => None,
        id => Some(
            id.parse()
                .map_err(|_| format!("step is a step's id or base, not {step}"))?,
        ),
    };
    Ok(Command::MeshStackEnd { item, op })
}

impl Editor {
    /// Ends `item`'s stack at step `op`, or at Base Mesh. One undo step;
    /// nothing when it ends there already.
    pub(crate) fn mesh_stack_end(&mut self, item: u64, op: Option<u64>) -> Result<()> {
        self.require_idle()?;
        if let Some(op) = op {
            self.op_index(OpRef { item, op })?;
        }
        let before = self.scene.clone();
        let stack = self
            .scene
            .item_mut(item)
            .and_then(|i| i.mesh_stack.as_mut())
            .ok_or("The item has no Mesh Stack")?;
        if let Some(op) = op
            && stack.ops.iter().any(|o| o.id == op && o.unplugged)
        {
            return Err("An unplugged step can't end the stack: wire it into the chain".into());
        }
        if !stack.set_end(op) {
            return Ok(());
        }
        self.refuse_loop(&before)?;
        self.record("End Mesh Stack".into(), before);
        Ok(())
    }
}

#[cfg(test)]
#[path = "stack_end_tests.rs"]
mod tests;
