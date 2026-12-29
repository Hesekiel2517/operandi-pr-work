## What's new

- **Bridge** in the Mesh Stack now joins groups of polygons as well as edges. Select polygons, add **Bridge**, and it joins them in the order you picked them and removes the ends (#2916).

## Build log

- #2916, rules BMO-01..20. New value `selectionType` (0 Edges, 1 Polygons; missing means Edges, so older scenes keep their result), saved feature `polygon_bridges`. `OpKind::selection_element` asks the values as well as the type, and is what the panel, capture and evaluation read now.
- The picking order lives in Select by Index's own numbers (`12,3,8`), for Bridge on polygons only; every other step still sorts them (MSS-43).
- Different from the reference on purpose: with nothing linked it bridges the open borders and deletes nothing (BMO-19); numbers made from the other kind do nothing and say so (BMO-16).
- Tests: `meshop_bridge_polygons.rs`, the measured cases on three cubes. No hand check yet.
