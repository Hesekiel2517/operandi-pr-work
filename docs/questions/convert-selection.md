# Convert Selection: what comes out

Spec convert-selection-2026-12-30 (CVS). Edges and points give the polygons
whose corners are all selected or on selected edges
(`selections/selection.rs` `convert`).

- **CVS-Q01 (open).** Not measured: holes, curves, several meshes at once,
  hidden and locked elements. Until then each active mesh converts its own
  selection, hidden and locked polygons are left out, and Convert refuses a
  mesh with curves or polylines in it, all as before.
