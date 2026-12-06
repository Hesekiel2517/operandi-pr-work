//! Lets quit skip a recovery journal write instead of waiting for it.
//!
//! Writing the recovery journal of a scene of tens of millions of polygons
//! is minutes of encoding, then seconds of writing. Quit used to wait for
//! all of it, only to delete the file afterwards. Now quit `abandon`s the
//! write: one still encoding never writes (the thread checks the gate
//! between encoding and writing, and the process may end before it gets
//! there), and only one already writing is waited for, so no half-written
//! temporary file is left behind.

use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Gate {
    abandoned: bool,
    writing: bool,
}

/// Shared between the app and one journal write.
#[derive(Clone, Default)]
pub(crate) struct JournalGate(Arc<Mutex<Gate>>);

impl JournalGate {
    /// The write's thread, after encoding: may it write the file? Once it
    /// says yes, `abandon` waits for the write.
    pub(crate) fn start_writing(&self) -> bool {
        let Ok(mut gate) = self.0.lock() else {
            return false;
        };
        gate.writing = !gate.abandoned;
        gate.writing
    }

    /// Quit: the write must not start. Returns whether it already has (the
    /// caller then waits for it, a matter of seconds).
    pub(crate) fn abandon(&self) -> bool {
        let Ok(mut gate) = self.0.lock() else {
            return true;
        };
        gate.abandoned = true;
        gate.writing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_write_abandoned_while_encoding_never_starts() {
        let gate = JournalGate::default();
        assert!(!gate.abandon(), "nothing to wait for");
        assert!(!gate.clone().start_writing());
    }

    #[test]
    fn a_write_already_under_way_is_waited_for() {
        let gate = JournalGate::default();
        assert!(gate.clone().start_writing());
        assert!(gate.abandon());
    }
}
