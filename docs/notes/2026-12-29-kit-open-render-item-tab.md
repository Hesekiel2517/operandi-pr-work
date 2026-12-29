## What's new

- A kit's button can now open the **Render** item on the kit's own tab, so
  you get to a renderer's settings in one click.

## Build log

- Leonard's point 6 on renderer kits (branch kit-open-render-item-tab, on
  top of PR #2899): `operandi.render.showItem [tab:<name>]`.
  `render/render_item_command.rs`. A UI command: no undo step, nothing
  saved. It never changes the renderer; a tab the picked renderer lacks is
  refused, and greys the button.
- Tests: `render_item_command_tests.rs`. Tried in the app on Linux with a
  button in a copy of `dot_render`; not on a Mac.
