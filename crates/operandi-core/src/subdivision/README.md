# `subdivision/`: subdivision surfaces (core)

Catmull-Clark subdivision surfaces. The main code is the owner file
`../subdivision.rs`; polygons carry their kind (`Face`, subdivision cage
...) in `MeshAttributes::representations`.

## Start here

- `../subdivision.rs`: the surface, levels and edge weights.
- `patches.rs`: the surface as patches for the graphics card to sample
  (see [SUBD_GPU_DESIGN.md](../../../../docs/SUBD_GPU_DESIGN.md)).
- `nurbs.rs`: a mesh as exact surfaces for STEP and IGES export.

## Testing

`tests.rs` (spec oracles), `patches/tests.rs`, `patches/polygonal_tests.rs`
(patches must sample to exactly the stored surface), and
`tests/subdivision_commands.rs`, `subdivide_loop.rs`.

## Gotchas

- The GPU patches and the CPU surface must agree exactly; the patch tests
  check that. Change both together.
- When only points or creases change, the viewport patches subdivision
  locally instead of rebuilding. Don't break that path (it is what keeps
  drags fast).

## See also

[SUBDIVISION.md](../../../../docs/SUBDIVISION.md).
