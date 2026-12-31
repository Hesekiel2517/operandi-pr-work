//! File > Import's command: another file's items join this scene, shown
//! but not selected (Jason, 2026-12-04).
//!
//! It used to go through the Assembly preset load, which selects every
//! top item that arrives (PB-31). A model file of thousands of parts then
//! arrived with thousands of items selected: in a component mode every one
//! of them was a mesh being worked on, each kept in its heavy, editable
//! form, and the next Delete took the lot. An import now leaves the
//! selection exactly as it was; loading an Assembly preset still selects
//! what it adds.
use crate::{Editor, Item, Result, Scene};
use std::collections::BTreeSet;

impl Editor {
    /// Add `scene`'s items, materials and animation to the scene as one
    /// undo step named "Import", the selection unchanged.
    pub(crate) fn import_scene(&mut self, scene: Scene) -> Result<()> {
        if self.session.pen_draft.is_some() {
            return Err("Finish or Cancel Pen before importing".into());
        }
        if self.i2_active() {
            return Err("Finish or Cancel the Extrude stage before importing".into());
        }
        self.require_idle()?;
        let mut candidate = self.scene_joined(self.scene.clone(), scene)?;
        keep_own_sky(&mut candidate, &self.scene);
        candidate.selection = self.scene.selection.clone();
        if candidate == self.scene {
            return Ok(());
        }
        self.next_item_id = self.next_item_id.max(candidate.next_id);
        let before = std::mem::replace(&mut self.scene, candidate);
        self.record("Import".to_string(), before);
        Ok(())
    }
}

/// The environments that arrived go below `before`'s own, so its sky keeps
/// showing (LEV-50). Each ray sees the newest environment, which is the
/// last in the item list.
fn keep_own_sky(candidate: &mut Scene, before: &Scene) {
    let own: BTreeSet<u64> = before.items.iter().map(|i| i.id).collect();
    let arrived = |i: &Item| i.environment.is_some() && !own.contains(&i.id);
    let sky = |i: &Item| i.environment.is_some() && own.contains(&i.id);
    let Some(first) = candidate.items.iter().position(sky) else {
        return;
    };
    let (skies, mut items): (Vec<Item>, Vec<Item>) = std::mem::take(&mut candidate.items)
        .into_iter()
        .partition(|i| arrived(i));
    items.splice(first..first, skies);
    candidate.items = items.into();
}
