//! The shading pie's Lux slots (viewport-modes trial, Jason 2026-12-19):
//! `Lux Preset <name>` switches this view's active meshes to Lux (the
//! engine named Advanced before) and applies that Lux preset. Lux is the
//! everything-on look (the Quality preset); Simple is the same engine with
//! the old Default style's look and nothing costly. Not an undo step: view
//! display never is.
use crate::view::advanced_view::{Detail, Preset};
use crate::view::view_display::Style;
use crate::*;

impl Operandi {
    /// Whether this view's active meshes show `preset`'s look now: Lux,
    /// and Simple's level for Simple, any richer level for the rest.
    pub(crate) fn lux_preset_is(&self, preset: Preset) -> bool {
        let s = &self.display.settings;
        let simple = s.drawing.advanced.detail == Detail::Simple;
        s.active.style == Style::Advanced && simple == (preset == Preset::Simple)
    }

    /// Switch the active meshes to Lux with `preset`.
    pub(crate) fn apply_lux_preset(&mut self, preset: Preset) {
        self.display.set_style(Style::Advanced, false);
        preset.apply(&mut self.display.settings);
        let label = Preset::CHOICES
            .iter()
            .find(|(p, _)| *p == preset)
            .map_or("", |(_, label)| *label);
        self.status = format!("Active meshes: Lux, {label}");
    }
}
