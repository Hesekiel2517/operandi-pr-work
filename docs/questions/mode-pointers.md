# Selection mode pointers

Jason, 2026-12-28: an arrow in Items; a crosshair with an icon for the mode
in Vertices, Edges and Polygons. What that leaves open:

- **MPT-Q01 (open).** Which pointer do Materials, Center and Pivot show?
  Until it's measured they keep the arrow (`mode_pointer.rs`,
  `selection_mode_pointer`, 2026-12-28).
- **MPT-Q02 (open).** Which pointer does each kind of tool show? NC-29 says a
  tool shows its own. Until it's measured every tool keeps the arrow it has
  today.
- **MPT-Q03 (open).** Does the crosshair change over an element, with Shift
  or Control held, or during a paint or lasso drag? Until it's measured it
  stays the same through all of them.
- **MPT-Q04 (open).** Do UV views use these pointers? Until it's measured
  they keep the arrow.
- **MPT-Q05 (open).** The size, the hot spot and where the mark sits. Today:
  Operandi's own drawing, a 19 pixel crosshair with an open middle, the hot
  spot in the middle and the mark down and right.
