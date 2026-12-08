# Operandi's patched rfd

This is rfd 0.17.2 from crates.io (by Bartłomiej Maryńczak and the rfd
contributors, MIT), with the changes in `operandi.patch`.

**Why:** on macOS, rfd reads the chosen file with `panel.URL().unwrap()`
inside the sheet's completion block. The Open panel can answer OK and
still have no URL: choosing an online-only Dropbox file it fails to fetch
does that (macOS logs "Sandbox extension failure: nil result ... for
finalURL"). The unwrap then panicked inside an AppKit callback and took the
whole app down (Leo, 2026-11-29). Upstream master still unwraps there.

**What the patch does:**

- `Panel::get_result` / `get_results` return `Option` instead of
  unwrapping; a missing URL or path, or an empty list, is `None`. Every
  caller in `backend/macos/file_dialog.rs` returns that `None` as the
  dialog's answer, the same as Cancel.
- A new public module, `rfd::operandi`, keeps a flag for that case:
  `take_unreadable_choice()` is true once after a panel was answered
  without a usable file, so the app can say why nothing opened
  (`crates/operandi-app/src/files/file_chooser.rs`).
- `#![allow(unused_unsafe, deprecated)]` in `lib.rs`: as a path
  dependency its lints aren't capped, and the newer objc2 in the lock file
  makes some of its `unsafe` blocks unnecessary.
- Dropped `.github/` (rfd's own CI) from the copy.

**Upgrading rfd:** copy the new release here, re-apply `operandi.patch`
(`patch -p0 < operandi.patch` from this folder, or by hand), and build.
Drop this copy if rfd stops unwrapping the panel's URL.
