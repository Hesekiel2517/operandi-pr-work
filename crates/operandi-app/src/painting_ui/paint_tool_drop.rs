//! #488: a paint tool leaves like any other tool. Q (the input map's
//! Drop) drops it wherever the pointer is, plain Esc drops it over a 3D
//! view on the factory map (SC-078, SC-080, UIC-24, UIC-66; drop_keys.rs),
//! and another tool coming on replaces it, as for a sculpt brush (SC-93).
//!
//! The input map's Drop only fires while an editor tool is live, and a
//! paint tool isn't one, so this takes the key at the start of the frame,
//! before `keyboard` reads it.
use crate::*;

impl Operandi {
    /// Start of a frame: the Drop chord, or plain Esc over a view, drops
    /// the paint tool. A focused field, a menu or a modal dialog keeps the
    /// key.
    pub(crate) fn drop_paint_keys(&mut self, ctx: &Context) {
        if self.painting.brush.tool.is_some() && self.take_side_tool_drop_key(ctx) {
            self.drop_paint();
        }
    }

    /// Called once a frame: a modeling, utility or draw tool that came on
    /// turns the paint tool off, so its handles get the drags.
    pub(crate) fn keep_paint_exclusive(&mut self) {
        if self.painting.brush.tool.is_some()
            && self.navigation.is_none()
            && (self.editor.session.has_active_task()
                || self.utility.is_some()
                || self.draw.is_some()
                || self.edge_click.is_some()
                || self.vertex_weld)
        {
            self.drop_paint();
        }
    }
}
