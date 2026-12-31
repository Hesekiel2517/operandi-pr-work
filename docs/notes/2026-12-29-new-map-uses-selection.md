## What's new

- **New vertex maps** start on what you have selected. With points, edges
  or polygons selected, only their points get a new weight, color or
  absolute morph map's starting value. With nothing selected, every point
  gets it, as before, except points of hidden or locked polygons.

## Build log

- New maps and the selection (NMS-01..16, branch new-map-uses-selection):
  `scene_items/new_map_points.rs`, used by `new_weight_map`,
  `new_color_map` and `new_morph`. Tests: `new_map_selection.rs`. Still
  open: `docs/questions/new-map-selection.md`. Not hand-checked.
