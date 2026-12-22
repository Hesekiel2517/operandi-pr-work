//! Zero on an item's transform (#1074, ITS-41): the value of its own
//! Position, Rotation or Scale moves into a new entry of its transform stack
//! right beside it, and the item's own value goes back to 0 (100%). Nothing
//! moves, so the channels an animator keys start from zero.
use crate::camera_props::TransformReset;
use crate::scene_items::transform_stack::{StackKind, StackSlot, TransformStack};
use crate::{Editor, Result, Transform};
use glam::DVec3;

/// The entries Zero makes for `part`; Shear has none.
fn kinds(part: TransformReset) -> &'static [StackKind] {
    match part {
        TransformReset::Position => &[StackKind::Position],
        TransformReset::Rotation => &[StackKind::Rotation],
        TransformReset::Scale => &[StackKind::Scale],
        TransformReset::Shear => &[],
        TransformReset::All => &StackKind::ALL,
    }
}

fn own_value(transform: &mut Transform, kind: StackKind) -> &mut DVec3 {
    match kind {
        StackKind::Position => &mut transform.translation,
        StackKind::Rotation => &mut transform.rotation,
        StackKind::Scale => &mut transform.scale,
    }
}

impl TransformStack {
    /// Moves `transform`'s value of `kind` into a new entry directly above
    /// it. The item's Shear shares its Scale's row and works outside the
    /// Scale, so a leaning item's Scale goes directly below instead: the
    /// same place between Shear and Scale.
    fn zero(&mut self, transform: &mut Transform, kind: StackKind) -> Result<()> {
        let leans = kind == StackKind::Scale && transform.shear != DVec3::ZERO;
        let value = own_value(transform, kind);
        if *value == kind.default_value() {
            return Ok(());
        }
        let own = self
            .slots
            .iter()
            .position(|s| *s == StackSlot::Primary(kind))
            .ok_or("The transform stack lost a primary entry")?;
        let row = own + usize::from(leans);
        self.insert(row, kind, format!("{} Zero", kind.label()))?;
        if let Some(entry) = self.extra_mut(row) {
            entry.value = std::mem::replace(value, kind.default_value());
        }
        Ok(())
    }
}

impl Editor {
    /// ITS-41 Zero on `items`, one undo step. Locked items are skipped, as
    /// Reset and Freeze skip them.
    pub(crate) fn zero_transform(&mut self, items: Vec<u64>, part: TransformReset) -> Result<()> {
        // UIC-307: a live tool is settled first (tool_yield.rs).
        self.require_idle()?;
        if items.is_empty() {
            return Err("Select an item".into());
        }
        let mut next = self.scene.clone();
        let mut locked = Vec::new();
        for &id in &items {
            let item = next.item_mut(id).ok_or("Missing item")?;
            if item.is_locked() {
                locked.push(id);
                continue;
            }
            let mut stack = item.transform_stack.take().unwrap_or_default();
            for &kind in kinds(part) {
                stack.zero(&mut item.transform, kind)?;
            }
            item.transform_stack = (!stack.is_default()).then_some(stack);
        }
        if locked.len() == items.len() {
            return self.scene.refuse_locked(&locked);
        }
        self.transform_note = (!locked.is_empty())
            .then(|| crate::scene_items::item_transform_ops::locked_note(locked.len()));
        if next == self.scene {
            return Ok(());
        }
        let before = std::mem::replace(&mut self.scene, next);
        self.record(part.step_label("Zero"), before);
        Ok(())
    }
}
