## What's new

- **Extrude**, Edge **Extend**, **Smooth Shift**, **Thicken**, **Edge Chamfer**, **Push** and **Flare** show their handles as soon as you pick them. No first click needed.
- Clicking in the view with one of these tools, without dragging, no longer changes the mesh or leaves something behind that you have to undo.
- Edge **Extend** has an **Apply** button that adds the new row in place, without moving it.
- **Right-click** in the view now places **Bend** and **Taper**, like a left click.

## Build log

- UIC-77, CS-01, CS-Q01 (Greg's report, Jason 2026-12-29, branch
  tool-handles-right-away): the flags are in `factory-tool-presets.toml`. A
  press on a tool that builds on the selection acts once the pointer has moved
  4 px (`viewport/handle_drag.rs` `still_a_click`); a fresh Extrude begins
  there too, so `Command::StartExtrude` is gone. Replaces N25 (the first Edge
  Extend click made the row in place; Apply does now) and the zero-size
  Extrude a click used to leave.
- Tests: `tools/click_start_tests.rs` (`selection_tools_*`,
  `edge_extend_apply_adds_the_row_in_place`, `typed_values_and_apply_still_work`).
- Left as they are: the tools whose click sets a point (Bend, Shear, Taper,
  Bulge, Vortex, Soft Move, knives, primitives, the copy tools' centres) and
  the ones where the click applies the result (Smooth, Jitter, Quantize,
  Linear Align, Radial Align, Array, Mirror, Scatter Clone).
- Right-click (RCT-01..07, UIC-320): with the tools above a right-click
  changes nothing and opens no menu; with Bend and Taper it acts like a left
  click (`right_click_placed_tool`). The other waiting tools and right drags
  aren't measured (`docs/questions/right-click-tools.md`), so they are as
  before. Tests: `tools/right_click_tools_tests.rs`.
- Not hand-checked.
