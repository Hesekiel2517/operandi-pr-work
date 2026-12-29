# Selection mode pointers

Spec MPT-01..16 (2026-12-28) covers the pointer in each selection mode. Open
or not built:

- **MPT-Q01 (answered 2026-12-28, MPT-01, MPT-02).** Materials shows a
  crosshair with its own mark; Center and Pivot show the arrow.
- **MPT-Q02 (partly answered 2026-12-28, MPT-08..10).** With a tool on, 3D
  views show one tool pointer, the arrow over a handle, and nothing during a
  drag. Measured with Move, Bevel, Cube and Radial Align, in Polygons and
  Items; every tool with Tool Properties follows that rule in those two modes
  (`viewport/tool_pointer.rs`, 2026-12-29). Still open, and on today's arrow
  meanwhile: Vertices, Edges, Materials, Center and Pivot, UV views, brushes,
  pens and click tools. Also open: the arrow over Bevel's and Cube's handles.
- **MPT-Q05 (open).** Does the pointer hide at the press or at the first
  movement? Ours hides at the first movement, so a plain click doesn't blink.
- **MPT-Q03 (open).** Does the crosshair change with Shift or Control held,
  or during a right-button lasso? Until it's measured it stays the same.
- **MPT-Q04 (answered 2026-12-28, MPT-14).** UV views use the same pointers.
