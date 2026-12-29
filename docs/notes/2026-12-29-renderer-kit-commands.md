## What's new

- A kit can now bring a renderer that runs as its own program, such as
  Octane. Pick it as the **Render** item's **Renderer** and **F9** and
  **Render Range** use it, with the picture in the Render window. Each such
  kit needs an update first.
- You can keep editing while such a kit renders. The picture shows the
  scene as it was when the frame started.

## Build log

- Doorway 1, part 2 (branch renderer-kit-commands, on top of PR #2887).
  `[[renderer]]` takes `command` instead of `[renderer.helper]`, settings as
  `[[renderer.setting]]`, and `snapshot = "none"`. Core:
  `kits/kit_render_job.rs` (job folder, report, `FrozenScene`). Cycles
  crate: `kit_renderer::render_by`. App: `render/render_by_command.rs`
  starts the command from `python_frame`. Python: `operandi.render_job`.
- `operandi.scene.snapshot job:<id>` reads the kept scene.
  `operandi.render.rendererSetting renderer:<id>` sets a renderer that
  isn't picked, for kits that move old settings over.
- Example kit `dot_render`, new in `fixtures/kit-corpus/report.txt`.
- A helper's frame now uses one scratch folder instead of two, and "wrote no
  combined picture" no longer says "the helper". No scene file change.
- Tests: `kit_command_renderers.rs` (core),
  `render_by_command_tests.rs` (app, with real Python).
- Not built: rendering this way without a window, keyframes on renderer
  settings. The Octane kit itself hasn't been changed.
