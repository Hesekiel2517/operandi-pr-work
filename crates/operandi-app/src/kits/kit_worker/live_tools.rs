//! One frame of the kits' `[[tool]]` tools.
use super::{Operandi, State};
use eframe::egui;
use operandi_core::kit_tool_background::Progress;

impl Operandi {
    /// Shows a preview the kit finished and starts on the next one, without
    /// waiting for either.
    pub(super) fn kit_tool_frame(&mut self, ctx: &egui::Context) {
        let wake = ctx.clone();
        let workers = &mut self.kit_pythons.workers;
        match workers
            .previews
            .poll(&mut self.editor, move || wake.request_repaint())
        {
            Progress::Idle | Progress::Working => {}
            Progress::Shown => ctx.request_repaint(),
            Progress::Failed(problem) => self.status = problem,
        }
        for kit in self.kit_pythons.workers.kits.values() {
            if let State::Running(running) = &kit.state {
                running.release_tool_meshes();
            }
        }
    }
}
