## What's new

- Clicking Vertices, Edges, Polygons or Items finishes what your tool made and
  keeps the tool on.

## Build log

- Clicking **Vertices**, **Edges**, **Polygons** or **Items** with a tool on
  finishes its result and leaves the tool on; its next use starts a new result
  on what the new mode covers (LSW-26 to LSW-39). Jason chose this on
  2026-12-30. It replaces his rule of 2026-11-05 for clicks; the keys still
  drop the tool. A layout's own command acts like the click (LSW-27).
- New command `ModeButton` (`selections/mode_button.rs`): Drop, the mode
  change and the restart on one staged copy. A tool with handles, or one that
  shows its result when picked, comes back armed (click_start.rs), so nothing
  shows or changes until the next click.
- Polygon Bevel, Smooth and Edge Bevel start in Items mode, on every polygon or
  every edge (`infer_whole_mesh`). What was picked before stays picked, also through
  undo. The Pen draws in Items, Edges and Vertices mode too (LSW-32, 35).
- Tools ours can't start in the new mode are still dropped. See
  `docs/questions/mode-buttons.md`.
- Undo right after the button goes back over the mode change in one press and
  closes the tool with it (`kept_by_mode_button`, LSW-37).
- Fixed on the way: what an armed tool's first click showed (a value typed
  before it, or Smooth's own result) wasn't in the undo step when a drag
  followed, so Undo left it on the mesh. The click is now the tool's first own
  step (`click_start.rs`).
