## What's new

- Typing a layout command in the Command box, or running one from a button in
  a side panel, no longer opens the layout with every side panel twice.
- A left side hidden when you quit keeps its width when you show it again.

## Build log

- UIC-195, UIC-198 (found while trying the layout fixes, 2026-12-30; branch
  layout-command-mid-draw). A layout line run by a docked panel ran while the
  dock tree was out drawing, and the old tree was then put back over the new
  layout. Such a line waits for the end of the frame
  (`window_line_waits`, window_pie.rs), as the zone command did.
- `lay_bar` measured the hidden tool bar of a side collapsed at launch as a
  collapsed tool bar and shrank it to a sliver. It leaves a collapsed side
  alone.
- Tests: `layout_memory_tests.rs`.
