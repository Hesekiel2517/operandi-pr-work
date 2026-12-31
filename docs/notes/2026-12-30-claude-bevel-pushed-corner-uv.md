## What's new

- **Edge Bevel** keeps the UV of a bevelled corner where another edge runs nearly in line with the bevelled one, as beside a Boolean cut. One of the polygons there used to lose it.

## Build log

- Found while fixing a folded bevel (PR 3039). `edges/edge_bevel_junctions.rs` `even_point` puts the corner off the unselected edge, but only one of the two polygons on that edge could read its UV, weight or color there. `Def::Inside` now also says how the polygon `across` sees the point; no point moves. Test: `edge_bevel_pushed_corner_uv.rs`. Not hand-checked in the app.
