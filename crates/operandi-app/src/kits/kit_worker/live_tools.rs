//! One frame of the kits' `[[tool]]` tools.
use super::Operandi;
use eframe::egui;
use operandi_core::kit_tool_background::Progress;

impl Operandi {
    /// UIC-161: a finished press on an event tool is a line in the History.
    fn log_kit_events(&mut self) {
        let lines = self.editor.take_kit_event_lines();
        if lines.is_empty() {
            return;
        }
        // The values the kit changed are part of that line.
        self.record_tool_values(false);
        for mut record in lines {
            record.time = self.history.now();
            self.history.log.push(record);
        }
    }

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
        self.log_kit_events();
    }
}
