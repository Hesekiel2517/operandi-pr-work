//! Progress and Cancel of a built-in import (File > Open or File > Import
//! of a big OBJ, STL, PLY...). The app runs a big file's import on a
//! worker thread behind the same progress window as a kit import; the
//! reader reports how far it is at each step it takes to a [`Progress`]
//! (the kit import's `kit_progress::ImportWatch` is one) and stops at the
//! next step after Cancel.
//!
//! The fractions are shares of the whole import, so one bar runs from 0
//! to 100% across reading the file, reading its contents and building the
//! meshes. Readers that report nothing inside their own step still move
//! the bar at the step's start and end.
use crate::Result;

/// The error a canceled import fails with (the app checks the watch, not
/// this text, to tell a Cancel from a real failure).
pub const CANCELED: &str = "canceled";

/// Where each step of an import starts, as a share of the whole. Timed on
/// an 8-million-triangle OBJ (300 MB, 4 cores, 2026-12-03): reading the
/// file took 5% (more from a slow disk, so it gets 10%), reading points
/// and polygons about 48%, building the meshes about 46% and checking the
/// scene under 2%.
pub(crate) const READING_FILE: f32 = 0.;
pub(crate) const READING_CONTENTS: f32 = 0.1;
pub(crate) const BUILDING_MESHES: f32 = 0.55;
pub(crate) const CHECKING: f32 = 0.98;

/// Whatever shows an import's progress and takes its Cancel.
pub trait Progress: Sync {
    /// The import is `fraction` (0..=1) of the way through, doing `text`.
    fn report(&self, fraction: f32, text: &str);
    /// Whether the person has asked the import to stop.
    fn canceled(&self) -> bool;
}

/// What a reader reports to; `none()` when nobody is watching (scripts,
/// thumbnails, tests).
#[derive(Clone, Copy)]
pub struct Steps<'a> {
    watch: Option<&'a dyn Progress>,
}

impl<'a> Steps<'a> {
    pub fn none() -> Self {
        Self { watch: None }
    }

    pub fn new(watch: &'a dyn Progress) -> Self {
        Self { watch: Some(watch) }
    }

    /// The import is `fraction` (0..=1) of the way through, doing `text`.
    /// Fails with [`CANCELED`] once the person has canceled.
    pub(crate) fn at(&self, fraction: f32, text: &str) -> Result<()> {
        let Some(watch) = self.watch else {
            return Ok(());
        };
        if watch.canceled() {
            return Err(CANCELED.into());
        }
        watch.report(fraction.clamp(0., 1.), text);
        Ok(())
    }

    /// [`Self::at`] for `done` (0..=1) of the step from `from` to `to`.
    pub(crate) fn within(&self, from: f32, to: f32, done: f32, text: &str) -> Result<()> {
        self.at(from + (to - from) * done.clamp(0., 1.), text)
    }

    /// Whether the person has canceled (for loops that check often but
    /// report rarely).
    pub(crate) fn canceled(&self) -> bool {
        self.watch.is_some_and(|w| w.canceled())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit_progress::ImportWatch;

    #[test]
    fn steps_report_shares_and_stop_after_cancel() {
        let watch = ImportWatch::new();
        let steps = Steps::new(&watch);
        steps.within(0.25, 0.75, 0.5, "Reading points").unwrap();
        let p = watch.progress();
        assert_eq!(p.fraction, Some(0.5));
        assert_eq!(p.text, "Reading points");
        watch.cancel();
        assert!(steps.canceled());
        assert_eq!(steps.at(0.9, "Building").unwrap_err(), CANCELED);
        // Nobody watching: never canceled, nothing reported.
        assert!(Steps::none().at(0.5, "x").is_ok());
        assert!(!Steps::none().canceled());
    }
}
