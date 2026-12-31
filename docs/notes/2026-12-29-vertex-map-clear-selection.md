## What's new

- **Clear** in the Vertex Maps and Statistics lists now empties only what you have selected. With nothing selected it still empties the whole map.
- **Edit Values** on weight and color maps tells you why when a setting changes nothing, and keeps its form open so you can fix it.

## Build log

- Clear follows the measured rules CUM-01..09 and 11 (Greg, 12-29). `scene_items/vertex_map_clear.rs`; tests in `vertex_map_clear.rs`. One difference on purpose: connected UVs keep the neighbours' shared corners (CUM-06, 07). Not built: with several maps picked, Clear still empties only the one right-clicked (CUM-10).
- Edit Values: the starting settings (WX-120) change nothing on a new map of 1, and OK closed the form without a word. Now `command_note` carries the reason and `run_value_edit` (`items/weight_map_forms.rs`) shows it. Test: `edit_values_says_when_nothing_changed`.
