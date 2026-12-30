## What's new

- The Left, Right and Lower Viewport zones are saved in the layout. Save
  Layout As and Rename Layout used to lose them, and so did a layout file
  copied to another computer.

## Build log

- UIC-191, LAY-Q11 (layout fix 3, 2026-12-30; branch layout-view-zones).
  `WindowLayout::zones` holds the zones that aren't closed on their starting
  content; the frame tree still never holds them. A closed zone's content is
  remembered like a turned view, so choosing it makes no private copy.
- `window-zones.json` (older builds, by layout name) moves into the layouts
  once (`adopt_old_zones`); the old file is left where it is. A panel this
  build lacks keeps its entry (LAY-49).
- What closing a zone puts back (`ZoneHomes`) belongs to each layout now.
- Tests: `layout_memory_tests.rs`, `window_pie_tests.rs`.
- A zone reopened from a saved UV layout docked beside the whole row, at the
  window's edge, because the two views shared a row with the side columns.
  `dock_tile_beside` gathers the views first (`gather`, edge_dock.rs).
