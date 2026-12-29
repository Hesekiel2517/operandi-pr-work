## What's new

- A **falloff** now shades meshes of up to 2,000,000 points. Before, the
  shading vanished without a word above 20,000, for example after a
  **Subdivide**.
- When a mesh is too big for the falloff's shading, dots or **Show Edge**
  lines, the 3D view says so.

## Build log

- The weights are worked out once and kept until the falloff, mesh, selection
  or placement changes (`viewport/falloff_weights.rs`); before, every view did
  it every frame, hence the old limit. Over 100,000 points the shading waits
  for the end of a drag that changes it, since each change rebuilds the mesh's
  drawing. Dots and Show Edge keep the 20,000 limit. Tests:
  `falloff_weights_tests.rs`; timings: `falloff_big_mesh_frames`
  (`graphics/falloff_frames_tests.rs`). Not hand-checked.
