## What's new

- The **Preview** window can draw with a renderer that runs as its own
  program, such as Octane, and follows the camera, your edits and the
  renderer's settings. Each such kit needs an update first.

## Build log

- Command renderers in 3D views, step 1 of 3 (branch kit-command-previews,
  on top of PR #2899). `[[renderer]]` takes `live_command`; Operandi runs it
  once per open Preview. `kits/kit_live_command.rs` (session folder, orders,
  report) sits under the same `LiveSession` a helper's live view uses.
  Python: `operandi.live_session`.
- With `snapshot = "none"` no render snapshot is built: the kit reads the
  newest scene with `live.scene_snapshot()`.
- A picture comes from memory (`show`) or from a file the renderer saved
  (`show_file`).
- Example kit `dot_render` draws live; its entry in
  `fixtures/kit-corpus/report.txt` changed, no other kit's did.
- No scene file change.
- Tests: `kit_live_commands.rs` (core), `preview_by_command_tests.rs` (app,
  with real Python).
- Not built: the 3D view (step 2), rendering without a window (step 3).
