## What's new

- **Convert to Polygons** works from fewer edges: two edges of a triangle, or two opposite edges of a four-sided polygon, now select it. When no polygon qualifies, the status bar says why.

## Build log

- Edges to polygons goes by corners: a polygon comes out when every corner is
  on a selected edge (CVS-01, 02; #2959, Jason, 2026-12-30, branch
  convert-edges-to-polygons). It needed every edge before.
  `selections/selection.rs` `convert`, `borrowed_selection.rs`
  `whole_polygons`; the message is `convert_ui.rs` (CVS-13). Tests:
  `convert_edges_to_polygons.rs`, `convert_ui_tests.rs`. Deliberate
  difference: the same rule from four edges on, where the reference is
  erratic (CVS-02). The Mesh Stack's own selection conversion is unchanged.
  Not hand-checked.
