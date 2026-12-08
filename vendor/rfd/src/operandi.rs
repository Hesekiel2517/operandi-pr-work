//! Operandi patch (see OPERANDI-PATCH.md in the crate folder).
//!
//! When the native panel answers "OK" but can't hand over the chosen file
//! (on macOS: an online-only Dropbox or iCloud file the panel failed to
//! fetch, whose URL comes back empty), the dialog's future resolves to
//! `None`, as for Cancel, instead of panicking. This flag lets the app tell
//! the two apart and say why nothing opened.
use std::sync::atomic::{AtomicBool, Ordering};

static UNREADABLE_CHOICE: AtomicBool = AtomicBool::new(false);

/// Records that the last panel was answered but gave no usable path.
#[allow(dead_code)] // only the macOS backend sets it
pub(crate) fn note_unreadable_choice() {
    UNREADABLE_CHOICE.store(true, Ordering::Relaxed);
}

/// True once after a panel was answered without a usable path; clears the
/// flag.
pub fn take_unreadable_choice() -> bool {
    UNREADABLE_CHOICE.swap(false, Ordering::Relaxed)
}
