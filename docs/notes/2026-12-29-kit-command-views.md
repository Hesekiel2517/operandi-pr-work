## What's new

- A **3D view** can draw live with a renderer that runs as its own program,
  such as Octane. Pick it in the view's **Display** menu. The grid,
  selection and handles stay on top. Each such kit needs an update first.

## Build log

- Command renderers in 3D views, step 2 of 3 (branch kit-command-views, on
  top of kit-command-previews). `StormView` opens the same `LiveSession` the
  Preview does, so a `[[renderer]]` with a `live_command` needs nothing more.
- A picture may come without distances (`show_file`, or `show` without
  `depth`). The view then takes the depth from Operandi's own surfaces, as
  the Cycles view does, and stretches a smaller picture over the view.
- A stopped or restarted session ends off the UI thread.
- Views that no kit renderer draws run the same code as before.
- No scene file change.
- Tests: `storm_by_command_tests.rs` (app, with real Python).
