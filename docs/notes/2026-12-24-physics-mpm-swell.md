## What's new

- A Material Body's points read a new simulation value, **swell**: how
  many times its size as made each point grows to (0.2 to 5, 1 by
  default), eased in over a frame. The body keeps its mass. Sand, snow
  and soil push apart when they swell and don't pull together below 1;
  liquids leave it aside. Rules can read how far a point has swollen as
  **swollen**.

## Build log

- Swelling material points (PHYS-Q64, `docs/questions/material-swell.md`;
  Leo, 2026-12-24, branch physics-mpm-swell, for the popcorn scene).
  `mpm_swell.rs` keeps each point's deformation against its size as made:
  the law sees it against the swollen size and its stress acts over the
  swollen volume. A new `swell` eases in over the frame's substeps from
  the `swollen` the last frame reached; applied at once, an elastic block
  told to be 0.7 of its size collapsed to a point. While a body shrinks
  it gets more substeps for the stretch it is under. Both solvers
  (MLS-MPM and position-based). Core lists `swell` in `KNOWN`, starting
  at 1, and refuses `swollen`. The physics crate's elastic material grows
  and shrinks cleanly but isn't offered in the app yet. Tests:
  `mpm_swell_tests.rs`, `physics_sim_values.rs`. GUI QA item 69, not
  hand-checked.
