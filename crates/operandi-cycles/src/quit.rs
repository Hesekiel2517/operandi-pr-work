//! Stopping Cycles before the app quits.
//!
//! Renders run on threads of their own. When the app returns from `main`
//! while one is still running, the system tears down what Cycles shares
//! between renders (its compiled graphics card programs and their locks)
//! under it, and the render thread's next step crashes the app
//! (2026-12-29: quitting with the Preview rendering). So the app calls
//! [`stop_renders`] last thing before it quits.
//!
//! The live viewport isn't counted here: dropping its `LiveSession` already
//! waits for Cycles.
use crate::{CANCEL, RenderControl};
use operandi_core::Result;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The renders running now, by a number of their own, with the command
/// word each one obeys (`RenderControl`).
#[derive(Default)]
struct Renders {
    state: Mutex<State>,
    ended: Condvar,
}

#[derive(Default)]
struct State {
    quitting: bool,
    next: u64,
    running: BTreeMap<u64, Arc<AtomicU32>>,
}

/// One running render; dropping it says the render has ended.
pub(crate) struct Running<'a> {
    renders: &'a Renders,
    id: u64,
}

impl Renders {
    const fn new() -> Self {
        Self {
            state: Mutex::new(State {
                quitting: false,
                next: 0,
                running: BTreeMap::new(),
            }),
            ended: Condvar::new(),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Counts a render in, or refuses it once the app is quitting (the
    /// Preview's full pass would otherwise start after its coarse one).
    fn enter(&self, command: &Arc<AtomicU32>) -> Result<Running<'_>> {
        let mut state = self.lock();
        if state.quitting {
            return Err("Cancelled".into());
        }
        let id = state.next;
        state.next += 1;
        state.running.insert(id, Arc::clone(command));
        Ok(Running { renders: self, id })
    }

    fn stop(&self, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        let mut state = self.lock();
        state.quitting = true;
        for command in state.running.values() {
            command.store(CANCEL, Ordering::Release);
        }
        while !state.running.is_empty() {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            state = self
                .ended
                .wait_timeout(state, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        true
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.renders.lock().running.remove(&self.id);
        self.renders.ended.notify_all();
    }
}

static RENDERS: Renders = Renders::new();

/// Held around each call into Cycles.
#[cfg_attr(not(feature = "cycles"), allow(dead_code))]
pub(crate) fn running(control: &RenderControl) -> Result<Running<'static>> {
    RENDERS.enter(&control.command)
}

/// Cancels every running render (Preview, F9, bakes, thumbnails), refuses
/// new ones from now on, and waits up to `limit` for Cycles to stop. False
/// when one is still running then. Only for quitting: there is no way back.
pub fn stop_renders(limit: Duration) -> bool {
    RENDERS.stop(limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopping_cancels_the_running_renders_and_waits_for_them() {
        let renders = Renders::new();
        let control = RenderControl::default();
        control.pause(); // A paused render has to stop too.
        let running = renders.enter(&control.command).unwrap();
        assert!(!renders.stop(Duration::ZERO), "one is still running");
        assert!(control.cancelled());
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(50));
                drop(running);
            });
            assert!(renders.stop(Duration::from_secs(60)));
        });
        assert!(renders.lock().running.is_empty());
    }

    #[test]
    fn no_render_starts_once_the_app_is_quitting() {
        let renders = Renders::new();
        assert!(renders.stop(Duration::ZERO), "nothing was running");
        let control = RenderControl::default();
        assert_eq!(
            renders.enter(&control.command).err().as_deref(),
            Some("Cancelled")
        );
    }
}
