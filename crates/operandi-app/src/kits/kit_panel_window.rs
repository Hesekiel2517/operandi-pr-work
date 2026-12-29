//! How big a kit panel's own window opens (#2872): as high as its content,
//! up to [`MAX_HEIGHT`]. A window the user resized keeps that size (UIC-183).
use crate::palettes::{Palette, WINDOW_MARGIN};
use crate::*;
use operandi_core::kit_panel;

/// Higher content scrolls until the user makes the window bigger.
const MAX_HEIGHT: f32 = 600.;

/// Window sizes this close are the same: the system rounds to pixels.
const SAME_SIZE: f32 = 1.5;

impl Operandi {
    /// The size `palette`, kit panel `id`'s window, opens with. `last` is
    /// the size it had: kept when the user chose it, not when it is the
    /// size Operandi gave it.
    pub(crate) fn kit_panel_opening_size(
        &mut self,
        ctx: &Context,
        palette: &Palette,
        id: &str,
        last: [f32; 2],
    ) -> [f32; 2] {
        let same = |a: [f32; 2]| (0..2).all(|i| (a[i] - last[i]).abs() <= SAME_SIZE);
        let fitted = self.palettes.fitted.get(&palette.hash).copied();
        if !same(palette.size) && !fitted.is_some_and(same) {
            return last;
        }
        let Some(height) = self.kit_panel_height(ctx, id, palette.size) else {
            return last;
        };
        let size = [palette.size[0], height];
        self.palettes.fitted.insert(palette.hash.clone(), size);
        size
    }

    /// How high a window `usual[0]` wide is that shows all of kit panel
    /// `id`; at least `usual[1]` for a panel with pictures or drawings of
    /// its own, whose height isn't known before they are drawn. `None`
    /// while its kit is off.
    fn kit_panel_height(&self, ctx: &Context, id: &str, usual: [f32; 2]) -> Option<f32> {
        let p = kit_panel::panel(id)?;
        let (sections, _) = super::kit_ui::panel_sections(&p);
        let tab = form::panel::Tab::new(&p.decl.label, sections);
        let state = self.dialog_memory.panel(&super::kit_ui::memory_key(id));
        // Only measures: nothing is drawn in it.
        let ui = Ui::new(
            ctx.clone(),
            Id::new(("kit-panel-measure", id)),
            egui::UiBuilder::new().invisible(),
        );
        let width = usual[0] - 2. * WINDOW_MARGIN;
        let form = form::panel::height_at(&ui, &tab, &state, width) + 2. * WINDOW_MARGIN;
        let draws = !p.decl.images.is_empty() || self.kit_pythons.adapters.has_widget(&p.kit);
        let least = if draws { usual[1] } else { 0. };
        Some(form.ceil().max(least).min(MAX_HEIGHT))
    }
}
