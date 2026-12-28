# Selection mode pointers

Spec MPT-01..16 (2026-12-28) covers the pointer in each selection mode. Open
or not built:

- **MPT-Q01 (answered 2026-12-28, MPT-01, MPT-02).** Materials shows a
  crosshair with its own mark; Center and Pivot show the arrow.
- **MPT-Q02 (partly answered 2026-12-28, MPT-08..10; not built).** With a
  tool on, the view shows one tool pointer, the arrow over a handle, and
  nothing during a drag. Measured in Polygons and Items only. Until it's
  built, a tool keeps the arrow it has today (`viewport/view_overlays.rs`
  `selection_mode_pointer`).
- **MPT-Q03 (open).** Does the crosshair change with Shift or Control held,
  or during a right-button lasso? Until it's measured it stays the same.
- **MPT-Q04 (answered 2026-12-28, MPT-14).** UV views use the same pointers.
