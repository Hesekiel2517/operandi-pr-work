//! The line over a graph level that says why it can't be edited (NG-83,
//! NG-298): a factory tool preset, a Node Material graph that is read only.
//! A refused edit lights it for a moment, so the refusal is seen where the
//! person is looking (Sylvain's QA, 2026-12-27).
use crate::node_canvas::schematic_look::MARK;
use eframe::egui::{Color32, Frame, Ui, vec2};
use std::time::Duration;

/// How long a refused edit keeps the line lit, in seconds.
const LIT: f64 = 3.;

/// Whether an edit was just refused on a level, and until when its line
/// stays lit.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Refusal {
    /// An edit was refused since the line was last drawn.
    pub(crate) asked: bool,
    /// In egui's time.
    until: f64,
}

impl Refusal {
    /// Seconds the line stays lit from `now`; 0 or less when it isn't.
    fn left(&mut self, now: f64) -> f64 {
        if std::mem::take(&mut self.asked) {
            self.until = now + LIT;
        }
        self.until - now
    }

    /// Draws the read-only line across the panel: `why`, then what `extra`
    /// adds.
    pub(crate) fn banner(&mut self, ui: &mut Ui, why: &str, extra: impl FnOnce(&mut Ui)) {
        let left = self.left(ui.input(|i| i.time));
        let (fill, text) = if left > 0. {
            ui.ctx()
                .request_repaint_after(Duration::from_secs_f64(left));
            (MARK, Color32::BLACK)
        } else {
            (Color32::TRANSPARENT, MARK)
        };
        Frame::new().fill(fill).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(text, why);
                extra(ui);
                ui.allocate_space(vec2(ui.available_width(), 0.));
            });
        });
    }
}
