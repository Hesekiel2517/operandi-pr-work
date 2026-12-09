//! The Inactive Meshes pie (`pie.inactive`, Ctrl+6): how this view draws
//! the meshes that aren't active (Leonard, 2026-12-09).
//!
//! Its slots are pie phrases (`pie_menu.rs`): `Toggle Inactive Invisible`,
//! `Toggle Inactive Same As Active` and `Toggle Show Weightmaps` flip the
//! view's Viewport Properties settings of the same names, and
//! `Inactive Shading <style>` sets the inactive meshes' shading style.
//!
//! Picking a style turns Make Inactive Invisible and Inactive Same As
//! Active off, since either would hide the style just picked; a style slot
//! shows its dot only while it is what the inactive meshes really draw
//! with. *Provisional* (PIE-INACTIVE-Q1 in SPECIFICATION_QUESTIONS.md),
//! like the Flat Shaded slot drawing with the Solid style (flat, unlit).
//! None of these is an undo step: view display never is.
use crate::*;

impl Operandi {
    /// Whether this view's inactive meshes draw with `style` now: the
    /// group's style, and neither override hiding it.
    pub(crate) fn inactive_style_is(&self, style: view_display::Style) -> bool {
        let s = &self.display.settings;
        !s.drawing.inactive_invisible
            && !s.drawing.inactive_same_as_active
            && s.inactive.style == style
    }

    /// Draw this view's inactive meshes with `style`, turning off the
    /// overrides that would hide it.
    pub(crate) fn set_inactive_style(&mut self, style: view_display::Style) {
        let d = &mut self.display.settings.drawing;
        d.inactive_invisible = false;
        d.inactive_same_as_active = false;
        self.display.set_style(style, true);
        self.status = format!("Inactive meshes: {}", style.label());
    }
}
