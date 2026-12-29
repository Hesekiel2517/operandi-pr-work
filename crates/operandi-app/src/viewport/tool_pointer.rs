//! When a view shows the tool pointer (spec MPT-08..10, `mode_pointer.rs`
//! draws it): with a tool on, away from its handles and between drags.
use super::*;

impl Operandi {
    /// Whether the open tool shows the tool pointer in 3D views. Measured in
    /// Polygons and Items; the other modes and the brush, pen and click
    /// tools keep the arrow until they are (docs/questions/mode-pointers.md).
    pub(super) fn tool_pointer_shows(&self) -> bool {
        let selection = &self.editor.scene.selection;
        self.editor.session.live.is_some()
            && matches!(selection.mode, Mode::Polygon | Mode::Item)
            && !self.tag_mode_active()
            && !self.playblasting()
            && !self.uv_tool_live()
    }

    /// Whether a press at `at` would take a handle rather than drag the tool
    /// from empty space: the tests `primary_press_gesture` makes, so the
    /// arrow shows exactly where a handle answers (MPT-09).
    pub(super) fn on_a_tool_handle(&self, at: Pos2, r: Rect) -> bool {
        self.handle_hit(at, r).is_some()
            || self.center_grip_hit(at, r).is_some()
            || self.axis_handle_hit(at, r).is_some()
            || self.falloff_hit(at, r).is_some()
            || self.meshop_handle_hit(at, r).is_some()
            || self.item_handle_hit(at, r).is_some()
    }

    /// MPT-10: a tool's own drag hides the pointer, on a handle or in empty
    /// space. Only once the mouse has moved, so a plain click doesn't blink.
    pub(super) fn tool_drag_hides_pointer(&self) -> bool {
        self.tool_pointer_shows()
            && self
                .navigation
                .as_ref()
                .is_some_and(|g| is_tool_drag(g) && g.last != g.start)
    }

    /// Whether the pointer rests over the view: no button is down, or a
    /// tool's press hasn't moved yet.
    pub(super) fn tool_pointer_rests(&self) -> bool {
        self.navigation.as_ref().is_none_or(is_tool_drag)
    }
}

/// Whether `gesture` drags the open tool's values.
fn is_tool_drag(gesture: &input::Navigation) -> bool {
    matches!(
        gesture.kind,
        input::GestureKind::Handle(..)
            | input::GestureKind::Haul(_)
            | input::GestureKind::Primitive(_)
    )
}
