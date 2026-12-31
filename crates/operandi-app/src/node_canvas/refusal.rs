//! The words by the pointer when a wire is refused (NG-34, NG-143), on
//! every graph: while the wire is over a port that can't take it, and
//! after it was let go there, until the pointer leaves or presses.
use super::gesture::{CanvasState, Preview};
use eframe::egui::{PopupAnchor, Pos2, Tooltip, Ui};

/// How far the pointer goes, in points, before the reason disappears.
const REACH: f32 = 24.;

impl CanvasState {
    /// Shows `now`, the reason the port under the wire refuses it, else
    /// the one kept from the last refused wire. `dropped` is this frame's
    /// reason, kept from here on.
    pub(super) fn show_refusal(
        &mut self,
        ui: &Ui,
        now: Option<&str>,
        dropped: Option<&String>,
        pointer: Option<Pos2>,
    ) {
        self.pointer = pointer;
        self.refused.take_if(|(at, _)| {
            let near = |p: Pos2| p.distance(*at) <= REACH;
            ui.input(|i| i.pointer.any_pressed()) || !pointer.is_some_and(near)
        });
        if let Some(why) = dropped.filter(|_| now.is_none()) {
            self.refuse(why.clone());
        }
        let kept = self.refused.as_ref().map(|(_, why)| why.as_str());
        if let Some(why) = now.or(kept) {
            let id = ui.id().with("wire-refused");
            Tooltip::always_open(ui.ctx().clone(), ui.layer_id(), id, PopupAnchor::Pointer)
                .show(|ui| ui.label(why));
        }
    }

    /// Keeps `why` by the pointer: a wire was refused, by the canvas or by
    /// the command it ran.
    pub(crate) fn refuse(&mut self, why: String) {
        self.refused = self.pointer.map(|at| (at, why));
    }

    /// Whether the wire being drawn was picked up off an input.
    pub(crate) fn wire_lifted(&self) -> bool {
        matches!(
            self.preview(),
            Preview::Wire {
                lifted: Some(_),
                ..
            }
        )
    }

    /// The reason shown by the pointer since the last refused wire.
    #[cfg(test)]
    pub(crate) fn refusal(&self) -> Option<&str> {
        self.refused.as_ref().map(|(_, why)| why.as_str())
    }
}
