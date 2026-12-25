//! One frame of the kits' `[[tool]]` tools.
use super::Operandi;
use eframe::egui;
use operandi_core::kit_tool_background::Progress;

impl Operandi {
    /// Shows a preview the kit finished and starts on the next one, without
    /// waiting for either.
    pub(super) fn kit_tool_frame(&mut self, ctx: &egui::Context) {
        let wake = ctx.clone();
        let previews = &mut self.kit_pythons.adapters.previews;
        match previews.poll(&mut self.editor, move || wake.request_repaint()) {
            Progress::Idle | Progress::Working => {}
            Progress::Shown => ctx.request_repaint(),
            Progress::Failed(problem) => self.status = problem,
        }
    }
}
