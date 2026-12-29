## What's new

- A renderer kit's settings can include files with a **Browse…** button,
  lists that follow what you pick, and buttons.

## Build log

- From Leonard's try of PR #2899 with the Octane kit, points 3 to 5; Evan
  asked for buttons too (branch renderer-kit-rows, on top of
  renderer-kit-follow-up's first commit).
- Files: `file`, `extensions` and `folder` on a string setting. Browse… sits
  under its row (UIC-116) and runs `operandi.render.rendererSetting`
  (UIC-165). `project_paths.rs` saves a renderer setting that is a path
  relative to the project (UIC-241). It isn't copied in (UIC-242), like
  caches and linked scenes: a colour config finds the files beside it.
- Changing choices: `choices_change` on the setting, then
  `operandi.renderer_choices()` or `operandi.render.rendererChoices`
  (`kits/renderer_choices.rs`). The list is app state, never in the scene;
  a value that isn't in it stays, is shown and is sent.
- Buttons: `[[renderer.button]]`, or `buttons` in a helper's list, under the
  rows of their tab and section. Grey while the line can't run or
  `enabled_by` says so (UIC-92).
- No scene file change. `dot_render` is 1.1.0 and shows all three.
- Tests: `kit_renderer_setting_hints.rs`, `kit_command_renderers.rs` (core),
  `renderer_settings_ui_tests.rs`, `render_by_command_tests.rs` (app).
- Left: item and material pickers (Evan's wish) are not part of this.
