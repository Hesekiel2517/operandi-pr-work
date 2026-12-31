//! The live renderer's progress line at the lower right of a 3D view
//! (Preferences > Display > 3D Information Overlays > Live Renderer
//! Progress): what the renderer drawing the view is doing, and for how long.
//!
//! The renderer's own status text is all it knows of the work, so the line
//! passes it on. Whether the view is still changing, and whether the picture
//! shown is the finished one of what the view shows now, are Operandi's to
//! say: a renderer's picture and status are a little behind the view.
use std::time::{Duration, Instant};

/// A view that changed this recently is still being moved or edited. The
/// line then says so, in one steady word: a fast renderer finishes a
/// picture for every step of an orbit, and the line would flicker.
const SETTLED: Duration = Duration::from_millis(300);

/// One view's progress since its camera or scene last changed.
#[derive(Default)]
pub(super) struct Progress {
    changed: Option<Instant>,
    /// How long the finished picture took to come.
    took: Option<Duration>,
    /// What the renderer last said it is doing.
    said: String,
}

impl Progress {
    /// The view's camera or scene changed: its picture starts again.
    pub(super) fn changed(&mut self, now: Instant) {
        self.changed = Some(now);
        self.took = None;
        self.said.clear();
    }

    /// The renderer's status text, when it could be asked. When it couldn't,
    /// the last text stays, so the line doesn't blink.
    pub(super) fn heard(&mut self, status: String) {
        self.said = status;
    }

    /// Whether the picture shown is the finished one of the view as it is
    /// now, looked at every frame.
    pub(super) fn finished(&mut self, now: Instant, finished: bool) {
        self.took = match self.changed {
            Some(changed) if finished => self.took.or(Some(now.duration_since(changed))),
            _ => None,
        };
    }

    pub(super) fn is_finished(&self) -> bool {
        self.took.is_some()
    }

    /// The line for the renderer `name`; `None` before it has anything to do.
    pub(super) fn line(&self, name: &str, now: Instant) -> Option<String> {
        let spent = now.duration_since(self.changed?);
        Some(if spent < SETTLED {
            format!("{name}: Updating")
        } else if let Some(took) = self.took {
            format!("{name}: Finished · {}", seconds(took))
        } else {
            let doing = match self.said.trim() {
                "" => "Drawing",
                said => said,
            };
            // Whole seconds: tenths would run while the picture refines.
            format!("{name}: {doing} · {} s", spent.as_secs())
        })
    }
}

/// How long a finished picture took: tenths while they matter.
fn seconds(took: Duration) -> String {
    if took < Duration::from_secs(10) {
        format!("{:.1} s", took.as_secs_f64())
    } else {
        format!("{} s", took.as_secs())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    #[test]
    fn the_line_follows_a_picture_from_change_to_finished() {
        let start = Instant::now();
        let mut p = Progress::default();
        assert_eq!(p.line("R", start), None, "nothing to draw yet");
        p.changed(start);
        assert_eq!(p.line("R", at(start, 100)).unwrap(), "R: Updating");
        assert_eq!(p.line("R", at(start, 400)).unwrap(), "R: Drawing · 0 s");
        p.heard("9 of 16 samples".into());
        let line = p.line("R", at(start, 2400)).unwrap();
        assert_eq!(line, "R: 9 of 16 samples · 2 s");
        // Finished wins over the last thing said, and its time stands still.
        p.finished(at(start, 3450), true);
        p.finished(at(start, 9000), true);
        assert!(p.is_finished());
        let line = p.line("R", at(start, 60_000)).unwrap();
        assert_eq!(line, "R: Finished · 3.5 s");
        // Drawn again without a change (materials baked meanwhile).
        p.finished(at(start, 61_000), false);
        assert!(!p.is_finished());
    }

    #[test]
    fn an_orbit_with_a_picture_for_every_step_shows_one_steady_word() {
        let start = Instant::now();
        let mut p = Progress::default();
        for step in 0..20 {
            p.changed(at(start, step * 50));
            p.finished(at(start, step * 50 + 20), true);
            let line = p.line("R", at(start, step * 50 + 30)).unwrap();
            assert_eq!(line, "R: Updating");
        }
        let line = p.line("R", at(start, 2000)).unwrap();
        assert_eq!(line, "R: Finished · 0.0 s");
    }

    #[test]
    fn long_pictures_show_whole_seconds() {
        assert_eq!(seconds(Duration::from_millis(9_940)), "9.9 s");
        assert_eq!(seconds(Duration::from_millis(83_400)), "83 s");
    }
}
