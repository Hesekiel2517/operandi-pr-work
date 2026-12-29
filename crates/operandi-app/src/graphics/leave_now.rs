//! Quitting while a render may still be running.
//!
//! An ordinary quit first tears down what the C++ libraries share (Cycles'
//! graphics card programs and their locks). A render thread still using
//! them then crashes the app on its way out (2026-12-29). Everything is
//! saved by the time these run, so there is nothing left to lose.
use std::time::Duration;

/// How long a quit waits for Cycles to stop. A cancelled render usually
/// stops at once; one that is preparing a big scene can take longer.
const RENDER_STOP_LIMIT: Duration = Duration::from_secs(5);

/// The end of a normal quit: waits for the renders to stop, then lets the
/// quit go on. When one won't stop in time, the process ends here.
pub(crate) fn after_renders_stop() {
    if !operandi_cycles::quit::stop_renders(RENDER_STOP_LIMIT) {
        crate::log_ring::log_line!("A render didn't stop in time; quitting without it.");
        leave_now();
    }
}

/// Ends the process at once, without the C++ libraries' own clean-up.
/// Windows stops every other thread before that clean-up, so an ordinary
/// exit does there.
pub(crate) fn leave_now() -> ! {
    #[cfg(unix)]
    // SAFETY: _exit takes a plain number, touches no memory of ours and
    // doesn't return.
    unsafe {
        libc::_exit(0)
    }
    #[cfg(not(unix))]
    std::process::exit(0)
}
