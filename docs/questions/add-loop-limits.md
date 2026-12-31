# Add Loop: Distance 2 and Offset from End

Measured 2026-12-31 (ADD-LOOP-LIMITS.md, ALL-xx) but not built with #3077,
which only took the limits away:

- **ALL-Q01 (open).** Distance 2 is always the clicked edge's length minus
  Distance 1 in the reference (ALL-11). Ours is a second distance of its
  own, used by **Both Sides**. Changing it changes what old settings do.
- **ALL-Q02 (open).** Offset from End isn't consistent in the reference
  (ALL-14, ALL-15). Ours stays: on, Distance 1 is measured from the clicked
  edge's far end, on every edge.
- **ALL-Q03 (open).** Split at 0 to 100 % only, and Add Point's 1 to 99 %:
  not measured, so both stay as they were (`edge_insert.rs`).
- **ALL-Q04 (open).** A first click right at a corner: ours starts at 1 or
  99 %, as before, so a click always gives a loop.
