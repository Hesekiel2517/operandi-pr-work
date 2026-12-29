## What's new

- **Boolean** keeps weight maps, color maps and morphs on the new points along
  a cut. They used to be empty there.
- **Boolean** cuts meshes with vertex normals, such as imported ones, instead
  of refusing them.

## Build log

- Maps on cut points (BOOL-13, BTY-50 to 53, branch boolean-keeps-maps).
  Answers BOOL-Q7 for Boolean; DRILL-Q4 stays open. Corner maps are blended
  like UVs (`mesh_carry/rebuilt.rs` `CornerMaps::Blend`); a cut point keeps
  the target's value and the driver's polygons theirs
  (`slicing/boolean_maps.rs`). A morph has one value a point, so the target's
  counts. Vertex normals weren't measured; BOOL-13 is our own rule there.
  Selection sets and SubD vertex weights on new points are as before.
- Tests: `cut_points_get_the_value_of_their_place`,
  `vertex_normals_and_corner_values_come_along`.
