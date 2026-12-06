//! Stops a big import before the computer runs out of memory.
//!
//! On Windows a program that asks for memory the system can't give is
//! closed at once, with no message; Linux kills it the same way. A tester
//! importing a 47-million-triangle OBJ on a 32 GB PC saw exactly that:
//! the progress bar reached about 70% and Operandi was gone (2026-12-06).
//!
//! The import's worker already asks its watch "has the person canceled?"
//! at every step (interchange/import_steps.rs). [`MemoryGuard`] sits in
//! front of that watch and also looks at how much memory the computer has
//! left; once that falls under [`floor`] it answers "canceled", so the
//! import stops at its next step, frees what it built and fails with
//! [`MemoryGuard::message`] instead of taking the app down with it.
//!
//! It can't catch everything: one step that asks for more than what is
//! left (a single huge mesh) still fails inside the step.
use operandi_core::interchange::Progress;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// The import stops once less than this share of the computer's memory
/// is left: 2 GB of 32. One step of a big import (building one mesh of a
/// few million polygons) can take a gigabyte or two, so the floor has to
/// leave room for the step that is running when it is reached.
const HEADROOM_SHARE: u64 = 16;

/// The floor on a small computer, where a sixteenth is too little to
/// finish a step with...
const HEADROOM_LEAST: u64 = 512 << 20;

/// ...and on a big one, where a sixteenth would stop imports that have
/// room to spare.
const HEADROOM_MOST: u64 = 4 << 30;

/// How often the guard reads the system's memory figures. Reading them
/// takes well under a millisecond, but the import asks "canceled?"
/// thousands of times a second.
const LOOK_EVERY: Duration = Duration::from_millis(100);

/// Marks "memory hasn't run short" in [`MemoryGuard::short`].
const FINE: u64 = u64::MAX;

/// Memory an import can still take before the system refuses or kills
/// it, in bytes; `u64::MAX` (no limit) where that can't be told.
///
/// Windows and Linux: free memory plus free swap (on Windows that is
/// what is left of the commit limit, the figure allocations fail at).
/// macOS grows its swap as needed and warns the person itself, so
/// nothing is read there.
pub(crate) fn headroom() -> u64 {
    if cfg!(target_os = "macos") {
        return u64::MAX;
    }
    let Ok(mut system) = sysinfo::System::new() else {
        return u64::MAX;
    };
    system.refresh_memory_specifics(sysinfo::MemoryRefreshKind::everything());
    match system.available_memory() {
        0 => u64::MAX,
        free => free.saturating_add(system.free_swap()),
    }
}

/// The headroom under which an import stops on a computer with `total`
/// bytes of memory.
pub(crate) fn floor(total: u64) -> u64 {
    (total / HEADROOM_SHARE).clamp(HEADROOM_LEAST, HEADROOM_MOST)
}

/// A watch that also reports "canceled" once memory runs short.
pub(crate) struct MemoryGuard<'a, F: Fn() -> u64 + Sync> {
    watch: &'a dyn Progress,
    /// Reads the headroom ([`headroom`]; tests pass their own).
    read: F,
    floor: u64,
    looked: Mutex<Option<Instant>>,
    /// The headroom that was under the floor, or [`FINE`].
    short: AtomicU64,
}

impl<'a> MemoryGuard<'a, fn() -> u64> {
    /// A guard in front of `watch` for this computer.
    pub(crate) fn new(watch: &'a dyn Progress) -> Self {
        let total = crate::graphics::free_memory::total_bytes();
        MemoryGuard::with(watch, headroom, floor(total))
    }
}

impl<'a, F: Fn() -> u64 + Sync> MemoryGuard<'a, F> {
    pub(crate) fn with(watch: &'a dyn Progress, read: F, floor: u64) -> Self {
        Self {
            watch,
            read,
            floor,
            looked: Mutex::new(None),
            short: AtomicU64::new(FINE),
        }
    }

    /// Reads the headroom if it hasn't been read for [`LOOK_EVERY`] and
    /// says whether memory has run short (it stays short once it has:
    /// the import is on its way out).
    fn is_short(&self) -> bool {
        if self.short.load(Ordering::Acquire) != FINE {
            return true;
        }
        let Ok(mut looked) = self.looked.try_lock() else {
            return false;
        };
        if looked.is_some_and(|at| at.elapsed() < LOOK_EVERY) {
            return false;
        }
        *looked = Some(Instant::now());
        let left = (self.read)();
        if left >= self.floor {
            return false;
        }
        self.short.store(left, Ordering::Release);
        true
    }

    /// What to tell the person when the guard stopped the import; `None`
    /// when it didn't (the import finished, failed by itself or was
    /// canceled by the person).
    pub(crate) fn message(&self) -> Option<String> {
        let left = self.short.load(Ordering::Acquire);
        (left != FINE).then(|| {
            format!(
                "this computer ran out of memory ({} left), so the import was stopped; \
                 nothing changed. Close other scenes or programs and try again, \
                 or import the file in smaller pieces",
                operandi_core::persistence::size_text(left)
            )
        })
    }

    /// `result` of the import this guard watched: a stop the guard asked
    /// for fails with its [`Self::message`] instead of "canceled".
    pub(crate) fn explain<T>(&self, result: Result<T, String>) -> Result<T, String> {
        match (result, self.message()) {
            (Err(_), Some(message)) => Err(message),
            (result, _) => result,
        }
    }
}

impl<F: Fn() -> u64 + Sync> Progress for MemoryGuard<'_, F> {
    fn report(&self, fraction: f32, text: &str) {
        self.watch.report(fraction, text);
    }
    fn canceled(&self) -> bool {
        self.watch.canceled() || self.is_short()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use operandi_core::interchange::CANCELED;
    use operandi_core::kit_progress::ImportWatch;

    #[test]
    fn the_floor_is_a_sixteenth_within_limits() {
        assert_eq!(floor(4 << 30), 512 << 20);
        assert_eq!(floor(32 << 30), 2 << 30);
        assert_eq!(floor(128 << 30), 4 << 30);
    }

    #[test]
    fn this_computer_has_headroom() {
        assert!(headroom() > 16 << 20);
    }

    /// Plenty of memory: the guard passes progress on and stops nothing.
    #[test]
    fn an_import_with_memory_to_spare_runs_on() {
        let watch = ImportWatch::new();
        let guard = MemoryGuard::with(&watch, || 8 << 30, 2 << 30);
        guard.report(0.5, "Building the meshes");
        assert!(!guard.canceled());
        assert_eq!(watch.progress().fraction, Some(0.5));
        assert!(guard.message().is_none());
        assert_eq!(guard.explain(Ok(1)), Ok(1));
        // A failure of the import's own keeps its text.
        let failed = guard.explain::<u8>(Err("bad file".into()));
        assert_eq!(failed, Err("bad file".into()));
    }

    /// Memory under the floor: the import is told to stop as a Cancel
    /// would, the person's own Cancel stays unset, and the failure says
    /// why.
    #[test]
    fn an_import_stops_when_memory_runs_short() {
        let watch = ImportWatch::new();
        let guard = MemoryGuard::with(&watch, || 1 << 30, 2 << 30);
        assert!(guard.canceled());
        assert!(!watch.is_canceled());
        let told = guard.explain::<u8>(Err(CANCELED.into())).unwrap_err();
        assert!(told.contains("ran out of memory (1.0 GB left)"), "{told}");
    }

    /// The person's Cancel is still a Cancel.
    #[test]
    fn a_cancel_is_not_blamed_on_memory() {
        let watch = ImportWatch::new();
        let guard = MemoryGuard::with(&watch, || 8 << 30, 2 << 30);
        watch.cancel();
        assert!(guard.canceled());
        assert!(guard.message().is_none());
    }
}
