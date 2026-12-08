//! #146 (Leo, 2026-11-29): the Items list's transform-target column in
//! Items mode. A click on an item's cross makes it the primary item, the
//! one the transform tools put their handle on and turn about; the other
//! selected items stay selected. An unselected item joins the selection
//! as the target, since only selected items move.
use crate::*;

impl Operandi {
    pub(crate) fn make_transform_target(&mut self, id: u64) {
        let scene = &self.editor.scene;
        if scene.selection.item == Some(id) {
            return;
        }
        let ids: Vec<u64> = std::iter::once(id)
            .chain(scene.selected_items().into_iter().filter(|&i| i != id))
            .collect();
        self.run(Command::SelectItems(ids));
    }
}
