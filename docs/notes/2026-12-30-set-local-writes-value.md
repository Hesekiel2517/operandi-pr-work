## What's new

- **Setup > Set > Position…** and **Rotation…**: **Local** now puts the item at the numbers you type, measured inside its parent. It used to add them to where the item already was.
- **World** rotation with two or three angles turns X first, then Y, then Z.
- For a **pivot**, **Local** sets the distance from the item's center instead of adding to it. For a **center** it still adds.
- Both also work on the item while you're in Vertices, Edges or Polygons mode.

## Build log

- Set Position and Set Rotation against SET.md (Jason, 2026-12-30: "lets get
  those going"). The public guide calls Local an offset and ours was built on
  that; measured on items, it writes the value (SET-03). World Rotation
  composed Z first; measured, X goes first (SET-05).
- Ours: Local Rotation writes the typed angles straight into the channels in
  the item's own order, so the numbers read back as typed (SET-05).
- The window forgets its numbers when another item is selected, and isn't
  kept across restarts any more (SET-12, SET-13).
- Centers and pivots against SET-20..26: a center's Local adds, a pivot's
  writes, both in the parent's units; World rotation on a center turns X first
  too. Open: `docs/questions/set-position-rotation.md`.
- Tests: `tests/set_position_rotation.rs`, the measured table.
