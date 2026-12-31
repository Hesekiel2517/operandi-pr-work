## What's new

- **Edge Bevel** no longer makes a side cross itself where points sit closer together than the **Inset**, such as at the corner of a letter cut in with a Boolean. Those points close to one instead.

## Build log

- Report (Jason, 2026-12-30): a "2" cut into a cube, both outlines bevelled. `edges/edge_bevel_folds.rs` `close_folds` adds the two places `collapse_rounds` left out: the round ends on an unbevelled edge, or every side of the polygon is bevelled. It acts only on a polygon whose new outline crosses itself, and only if the closed one doesn't. Tests: `edge_bevel_packed_points.rs` (1, 2 and 4 segments). Not built: the tiny strip pieces at such a corner can still be twisted while the Inset is about the size of the gaps, and an Inset of half a stroke's width still folds the stroke. Seen on the way, not from this change: a corner pushed off a nearly parallel edge loses its UV on the polygon across it, at any Inset. The smears in the same report are the measured shading rule (KC-63a), unchanged; Recalculate Vertex Normals clears them, and the guide now says so.
