//! Free a closed scene off the UI thread, and not at all on quit.
//!
//! A big scene is millions of small heap blocks (each polygon owns its
//! point list, and its UV list and names when it has them), and freeing
//! them one by one took a tester's 47M-polygon scene five minutes on
//! Windows (GPU memory review B5 / O7, 2026-12-04). `scenes.rs`
//! `free_in_background` hands the scene and its history to a thread; this
//! does the same for the rest of what a closed scene leaves behind (its
//! saved copy, recovery copy, tool state and CPU caches).
//!
//! On quit there is nothing to wait for at all: `forget_on_quit` leaves
//! the scenes to the operating system, which takes the whole process's
//! memory back in one go.

/// Name of the freeing thread, so it is easy to spot in a profiler.
const THREAD_NAME: &str = "free closed scene data";

/// Drop `value` on a thread of its own. If no thread can be started, it is
/// dropped here instead, as before: `spawn` drops the closure it could
/// not run, and `value` with it.
pub(crate) fn drop_in_background<T: Send + 'static>(value: T) {
    let _ = std::thread::Builder::new()
        .name(THREAD_NAME.into())
        .spawn(move || drop(value));
}

/// Leave `value` unfreed: the process is quitting and the operating
/// system reclaims its memory at once. Only for plain data (scenes,
/// history): nothing whose drop closes files or stops helper processes.
pub(crate) fn forget_on_quit<T>(value: T) {
    std::mem::forget(value);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    /// Reports the thread it was dropped on.
    struct Witness(mpsc::Sender<Option<String>>);
    impl Drop for Witness {
        fn drop(&mut self) {
            let name = std::thread::current().name().map(str::to_owned);
            let _ = self.0.send(name);
        }
    }

    #[test]
    fn the_value_is_dropped_on_a_thread_of_its_own() {
        let (send, receive) = mpsc::channel();
        drop_in_background(Witness(send));
        let name = receive
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("dropped");
        assert_eq!(name.as_deref(), Some(THREAD_NAME));
    }
}
