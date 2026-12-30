## What's new

- **Select Next Mode** with a tool on now only drops the tool: the selection
  mode and the selection stay. Before, with **Space** set to it (as **Use
  Space for Modes** does), dropping a tool in **Polygons** jumped to
  **Vertices**. Press it again to change the mode.

## Build log

- Reported on Discord 2026-12-29. The rule is the one measured on the
  next-mode command for #2653; until now only the **Space Bar** setting
  followed it. `select_next_mode` (`tools/mini_properties.rs`) calls
  `drop_any_tool` first, so every key, menu and script gets it.
- Drop put on Space by hand already kept the mode; a test now holds that.
- Unchanged: the "Use Space for Selection Modes?" note still swaps the two
  keys, and Shift+Space drops a tool first only with the **Space Bar**
  setting on.
- Tests: `select_next_mode_on_space_only_drops_the_tool`,
  `drop_on_space_keeps_the_mode` (`space_tap_tests.rs`). Not hand-checked.
