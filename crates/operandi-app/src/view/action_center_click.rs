//! Element and Screen Action Centers in the views (AC-RULES v6: C-ELEM,
//! A-ELEM, C-SCREEN, A-SCREEN). Choosing one puts it in force at once;
//! after that every press off the tool's handle picks (Element) or places
//! (Screen): `element_press` and `place_center_press` in
//! `viewport/handle_drag.rs`. What a press does under each Action Center
//! is core's `ActionContext::press`; the transform tools ask it in
//! `pointer_input.rs`.
use crate::*;
use glam::DMat3;

impl Operandi {
    /// Element chosen by name (the Action Center menu, a pie). It is in
    /// force at once: the world origin with World axes until an element is
    /// picked, not whatever Action Center was on before. Choosing it again
    /// keeps the last pick.
    #[cfg(test)]
    pub(crate) fn choose_element_center(&mut self) {
        self.choose_named_center("element");
    }

    /// Screen chosen by name. It is in force at once: the centre where
    /// Automatic's is now (the middle of the box round what the tool
    /// moves), with the view's axes as they are now (A-SCREEN). Every
    /// press off the handle then places it again.
    #[cfg(test)]
    pub(crate) fn choose_screen_center(&mut self) {
        self.choose_named_center("screen");
    }

    /// A named mode of the Action Center table chosen by its key
    /// (`action_center_menu.rs`).
    #[cfg(test)]
    pub(crate) fn choose_named_center(&mut self, key: &str) {
        if let Some(mode) = operandi_core::NamedMode::named(key) {
            self.choose_pick(crate::view::action_center_menu::Pick::Mode(mode));
        }
    }

    /// Screen at world point `center`, with this view's axes: X to the
    /// right, Y up, Z toward the viewer.
    pub(crate) fn screen_context(&self, center: DVec3) -> ActionContext {
        let (_, right, up, forward) = self.camera.basis();
        ActionContext {
            center: CenterMode::Screen(operandi_core::PickedPoint::new(center)),
            axis: AxisOrientation::Screen(operandi_core::PickedFrame::from_basis(
                DMat3::from_cols(right, up, -forward),
            )),
        }
    }
}
