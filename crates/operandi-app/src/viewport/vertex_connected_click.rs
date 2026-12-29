//! Vertices mode: a double-click on a point selects every point connected
//! to it (DCL-01). With Shift, every piece with a selected point grows
//! (DCL-03); with Ctrl everything is deselected (DCL-06). The first press picked the point as an ordinary click; the
//! second runs one command as one more step (UIC-243).
use super::*;

impl Operandi {
    /// The second press of a double-click on a point: plain, with Shift or
    /// with Ctrl. Any other press falls through to ordinary picking.
    pub(super) fn vertex_connected_double_click(
        &mut self,
        pos: Pos2,
        r: Rect,
        mods: Modifiers,
        now: f64,
        delay: f64,
    ) -> Option<input::GestureKind> {
        if self.editor.scene.selection.mode != Mode::Vertex {
            return None;
        }
        // Taken, not peeked: after a double-click, a third press starts over.
        let (first_time, first_pos, first_mods) = self.last_component_press.take()?;
        // A plain click after a Shift+click starts a new selection.
        let remove = removes(mods);
        if !(mods.is_none() || mods.shift_only() || remove)
            || first_mods != mods
            || now - first_time > delay
            || first_pos.distance(pos) > EDGE_DOUBLE_CLICK_DISTANCE
        {
            return None;
        }
        // Picked only on the second press, so an ordinary click on a big
        // mesh still costs one pick.
        let Some(&(item, Component::Vertex(vertex))) = self.click_hits(pos, r).first() else {
            return None;
        };
        if remove {
            self.run(Command::ClearSelection);
            self.selection_status();
            return Some(input::GestureKind::Blocked);
        }
        // The first press selected it, unless it was undone in between or
        // picked on a Mesh Stack's result, which has its own selection.
        let selection = &self.editor.scene.selection;
        if !selection.vertices_of(item).contains(&vertex) {
            return None;
        }
        if self.run_ok(Command::Selection(SelectionOperation::Connected)) {
            let total = self.editor.scene.selection.component_count();
            self.status = format!("Select Connected: {total} selected Vertices");
        }
        Some(input::GestureKind::Blocked)
    }

    /// After a Ctrl press in Vertices mode: when it took nothing out of the
    /// selection (`before` components), it is no first press of a
    /// double-click, so Ctrl+double-clicking an unselected point keeps the
    /// rest (VDC-Q03).
    pub(super) fn forget_idle_vertex_remove(&mut self, mods: Modifiers, before: usize) {
        let selection = &self.editor.scene.selection;
        if selection.mode == Mode::Vertex && removes(mods) && selection.component_count() == before
        {
            self.last_component_press = None;
        }
    }
}

/// Ctrl and no other key. Off the Mac `command` is Ctrl too.
fn removes(mods: Modifiers) -> bool {
    mods.ctrl && !mods.shift && !mods.alt && !mods.mac_cmd
}
