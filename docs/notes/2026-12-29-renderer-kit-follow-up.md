## What's new

- **Maximum Quality** on the **Render** item greys out for a kit renderer
  that has a sample setting of its own.

## Build log

- From Leonard's try of PR #2899 with the Octane kit (branch
  renderer-kit-follow-up). `operandi.on("render_settings_changed", ...)`
  tells a kit which Render item rows changed (`kits/scene_changes.rs`
  `render_differences`). `ignores = ["samples"]` on `[[renderer]]` or in a
  helper's list greys the row (UIC-92, `render_item_ui.rs`
  `samples_unused`), and Statistics leaves its Samples row out.
- Tests: `a_kit_hears_which_render_rows_changed`,
  `maximum_quality_greys_out_for_a_renderer_with_its_own_samples`, and
  `ignores` in `kit_command_renderers.rs`.
- `previews` on the render job passes on the hint of PR #2901 to renderers
  that run a command (`JobFile`, `RenderJob`). Test:
  `only_a_watched_render_asks_the_kit_for_pictures_so_far`.
- Left: a drag is told when it ends, as every other change is.
