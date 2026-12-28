## What's new

- **Edge Bevel** and **Edge Chamfer** on a loop give all the new polygons the
  same material. One of them used to take the other side's: a gray square in
  the rim of a coloured cylinder, or two on a cube.

## Build log

- #2750. Each strip copied the polygon left of its edge, read from the lower
  point number to the higher, so the side flipped where a loop's numbers wrap
  round. New `edges/edge_strip_side.rs` picks one side for a whole run of
  edges: the one with more polygons. Part, polygon sets and smoothing follow
  the material. UVs keep their own measured rules.
- The side is our own choice: `docs/questions/edge-bevel-strip-material.md`.
- Tests: `tests/edge_bevel_strip_material.rs`. Not hand-checked.
