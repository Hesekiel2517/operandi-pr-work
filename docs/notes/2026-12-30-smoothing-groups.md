## What's new

- **Smoothing groups** can be set by hand. **Geometry > Polygon > Set Smoothing Group...** gives the selected polygons a group, and **Geometry > Smoothing Group Manager...** opens a palette with a button for every letter and digit: click one to put the selected polygons in that group or take them out, Option/Alt+click to select its polygons.
- **Select by Smoothing Group** and **Expand Selection by Smoothing Group** find polygons by their group. In **Materials** mode (**4**) with the tag type on **Smoothing Group**, clicking a polygon selects every polygon with exactly the same group.
- With a material's **Smoothing Groups** on **Force**, polygons without a group follow the smoothing angle again instead of always turning smooth.

## Build log

- Smoothing groups (Jason, 2026-12-30: "lets get those going"), from
  SMOOTHING-GROUPS.md (SMG-01..51). Core `polygons/smoothing_groups.rs`:
  `Command::SmoothingLabel` (one undo step, every selected mesh) and
  `SelectRequest::SmoothingGroup`. App `polygons/smoothing_group_ui.rs`: the
  two dialogs and the palette. Commands `poly.setSmooth`, `poly.smgp` and
  `select.smgp` have the reference's names and arguments, and run without a
  window too.
- `shading.rs`: Force joined two polygons without a label at any angle; the
  measured table (SMG-51) says the angle decides there. The whole table is a
  test now. SS-Q07 is settled (SMG-50).
- Ours: spaces typed in a label are dropped (SMG-03); with points or edges
  selected Set says why nothing changes (SMG-12).
- Materials mode by Smoothing Group compares the whole label (SMG-35). Ours:
  it fills the polygon selection, as the other tag types do here, so the
  polygon tools work on it; Shift and Ctrl+click add and remove.
- Open: `docs/questions/smoothing-groups.md`.
- Tests: `tests/smoothing_groups.rs`, `smoothing_group_ui.rs`.
