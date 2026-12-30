## What's new

- Quitting while the Preview or a render is still running no longer crashes.
- When something goes wrong inside a Cycles render, you get a message and
  Operandi stays open. Before, it could close the whole app.

## Build log

- Mac crash report of 2026-12-29 (test build 51a15f884): the main thread was
  in `exit()` and the Preview's Cycles thread threw in `PathTrace::path_trace`.
  The likely error, from reading the code (the report doesn't name it): the
  render thread took `g_shaderCacheMutex` (`metal-kernel-cache-threads.patch`,
  #2695) after the exit had destroyed it, which throws on macOS. Three fixes:
  `quit.rs` cancels the renders and waits up to 5 s before the app leaves
  (`graphics/leave_now.rs` ends the process if one won't stop); that lock is
  never destroyed; `render-thread-errors.patch` turns anything thrown on
  Cycles' render thread into the render's error.
- **Rerun `scripts/build-cycles.sh`** (ABI 54). The script now also takes a
  changed patch in a checkout that has the old one.
- Tests: `quit.rs`, `render_error_tests.rs` (with a processor-only Cycles on
  Linux: they pass, and abort the test program without the patch). Not
  checked: quitting during a render on a Mac, by hand or on its graphics card.
