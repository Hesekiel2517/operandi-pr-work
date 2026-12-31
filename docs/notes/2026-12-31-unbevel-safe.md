## What's new

- **Unbevel** no longer damages a mesh whose bevels have several rows or meet at a corner. It says it can't take those back yet, and changes nothing.
- Edge commands that remove points work when points or polygons are still selected from another mode.

## Build log

- Reported by Jason. With all 12 edges of a cube beveled, Unbevel said it worked and left 16 points at one segment and 128 at four, instead of 8: it paired up points that belong to more than one strip. Refused now; the right result for those bevels is being measured.
- `publish_edge_edit` drops the point selection when points went and the polygon selection when polygons went, because their numbers no longer mean the same ones. Undo brings both back.
- Tests: `crates/operandi-core/tests/unbevel_refusals.rs`. Not hand-checked.
