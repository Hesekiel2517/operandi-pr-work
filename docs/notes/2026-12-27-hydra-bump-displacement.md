## What's new

- **Bump** and **Displacement** show in Storm, Arnold and 3Delight. Bump has
  the depth it has in Cycles, with or without UVs. Displacement really moves
  the surface, cut as finely as **Settings > Geometry** says. Storm on the Mac
  still draws no bump on materials with image maps.

## Build log

- Displacement: core `render/displaced_mesh.rs` splits the triangles and
  moves their points as Cycles does (read from its source), and
  `operandi-cycles` `snapshot_displacement.rs` does it to a snapshot's meshes
  before they go out. Copies stay instances unless their height depends on
  where they stand. All displaced surfaces together stop at about 4 million
  triangles (400,000 live) by cutting coarser, with a note.
- Bump: `materialx/tree_relief.rs` tilts the normal with `heighttonormal`
  read against the world position, only in the document renderers get
  (`document_for_renderer`). USD and `.mtlx` files still leave bump out,
  because Operandi would read those nodes back wrongly.
- Tests: `displaced_mesh_tests.rs`, `snapshot_displacement_tests.rs`,
  `tree_relief_tests.rs` (against Cycles' Bump sums) and
  `kit_renderer_hydra_relief_tests.rs` (Storm: brightness of a bumped face
  within 3 %, outline of a displaced cube as Cycles draws it).
- Not carried: displacement inside a Node Material's graph (the notes say
  so). First Mac renders beside Cycles found and fixed the way points move
  (blended corner normals). Picture bump in Arnold and 3Delight still differs
  from Cycles; being looked into.
