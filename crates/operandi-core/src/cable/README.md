# `cable/`: cable geometry, growth and simulation (core)

The maths behind three Mesh Stack ops that turn curves into cables:
**Cable Geometry** (cable meshes with profiles, bundles, ties and
stripped ends), **Cable Grow** (curves growing along a tree over time) and
**Cable Sim** (cable physics, baked). Ported from qkCableKit.

The ops themselves (their settings and the Mesh Stack glue) live in
[`meshops/`](../meshops/README.md) as `meshop_cable_geometry.rs`,
`meshop_cable_grow.rs` and `meshop_cable_sim.rs`.

## Start here

- Cable Geometry: `cable_inputs.rs` (prepares the paths) →
  `cable_topology.rs` (junctions, roles) → `cable_frames.rs` and
  `cable_sections.rs` (frames and rings along a path) → `cable_build.rs`
  (the mesh). Extras: `cable_profiles.rs`, `cable_bundle.rs`,
  `cable_ties.rs`, `cable_strands.rs`, `cable_materials.rs`.
- Cable Grow: `cable_grow_tree.rs`.
- Cable Sim: `cable_sim_rod.rs` (the rod system), `cable_sim_newton.rs`
  (the solver, a discrete Cosserat rod), `cable_sim_scene.rs` (pins and
  colliders), `cable_sim_bake.rs` (bake loop, cache, playback).
- `cable_tie_points.bin` / `cable_tie_polys.bin`: the cable tie's mesh,
  loaded as data.

## Testing

- `tests/meshop_cable_geometry.rs`, `meshop_cable_grow.rs`,
  `meshop_cable_sim.rs`.
- `cargo test --locked --workspace -- meshop_cable_` runs all three.

## Gotchas

- Topology depends only on settings, never on point positions or time:
  the ring count is `(input points − 1) × Subdivide + 1`, a tie's polygon
  count never changes with the pose. That keeps animation and the GPU
  patching cheap. Keep it that way.
- Randomness is seeded per strand, never from positions or time, so the
  same seed gives the same result.
- Fixed topology keeps duplicate points on purpose (the point count must
  not change).

## See also

User guide pages: `docs/guide/src/curve/cable-geometry.md`,
`cable-grow.md`, `cable-sim.md`.
