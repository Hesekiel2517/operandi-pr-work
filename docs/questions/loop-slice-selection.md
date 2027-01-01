# Loop Slice and the other slice tools: what is selected afterwards

Measured 2027-01-01 (selection-after-slicing spec, SAS-01..27); Loop Slice's
first case also by Jason's own hand (2026-12-31).

- **LS-Q21 (answered 2027-01-01, SAS-01..12).** Loop Slice adds every new
  point, all the new loops with the short pieces between them, and every piece
  of the cut polygons to what was selected, from Edge and from Polygon mode.
  Select New Polygon off selects nothing new and drops what was cut.
  *Our own choice (SAS-08):* with Split, both sides of every gap are selected.
- **LS-Q22 (answered 2027-01-01, SAS-20..44).** Polygon, Axis, Edge, Pen and
  Curve Slice never select their new points or edges; a selected polygon that
  is cut keeps all its pieces selected. Add Loop selects what it made only when
  started in Polygon mode with the polygons it cuts selected, and then cuts only
  those. *Not built yet:* Edge Slice still leaves one piece of a cut polygon
  selected, and Add Loop cuts the whole ring and selects its new loop in Edge
  mode only (`slice.rs` `preview`, `add_loop_split.rs`).
- **LS-Q23 (open).** Loop Slice with a profile: is every loop, with the pieces
  between, selected as with Count above 1? Built that way, as the same rule
  (both ends new) decides it; no test holds it (`loop_slice_select.rs`).
- **LS-Q24 (open).** In Edge mode with edges selected the reference's Slice
  cuts nothing (SAS-24); ours cuts. Unchanged; Jason's call.
