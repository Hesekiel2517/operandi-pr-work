//! Convert to Vertices / Edges / Polygons as the app runs it (the Select
//! tab, Alt+1 / 2 / 3 and the mode buttons with Alt): when nothing comes
//! out, the status bar says why (CVS-13).
use crate::*;

impl Operandi {
    /// Runs Convert to `to`. The mode switches even when nothing qualifies
    /// (CVS-10), and the selection it came from stays in its own mode
    /// (CVS-12), so an empty result needs a word.
    pub(crate) fn convert_selection(&mut self, to: Mode) {
        let from = self.editor.scene.selection.mode;
        if !self.run_ok(Command::Selection(SelectionOperation::Convert(to))) {
            return;
        }
        let count = |mode| {
            let mut selection = self.editor.scene.selection.clone();
            selection.mode = mode;
            selection.component_count()
        };
        if count(to) == 0 && count(from) > 0 {
            let (what, mode) = noun_and_mode(from);
            self.status = format!(
                "{}. Your {what} are still selected in {mode} mode.",
                gives_nothing(from, to)
            );
        }
    }
}

fn noun_and_mode(from: Mode) -> (&'static str, &'static str) {
    match from {
        Mode::Vertex => ("points", "Vertices"),
        Mode::Edge => ("edges", "Edges"),
        _ => ("polygons", "Polygons"),
    }
}

/// Why a selection turns into nothing.
pub(crate) fn gives_nothing(from: Mode, to: Mode) -> &'static str {
    match (from, to) {
        (Mode::Edge, Mode::Polygon) => "No polygon has all its corners on the selected edges",
        (_, Mode::Polygon) => "The selected points don't make a whole polygon",
        (_, Mode::Edge) => "No edge joins the selected points",
        _ => "The selection gives no points",
    }
}
