## What's new

- **Edge Weight follows a falloff.** Edges, points and weight maps each get their
  share of the weight, fading out where the falloff does. Pick the falloff before or
  after you open the tool, and drag its handles to see the weights change.

## Build log

- Edge Weight under a falloff (FET-14, FET-50..52; Greg, Discord 2026-12-29, branch
  weights-falloff, on top of bridge-falloff). `weight_map_values.rs` has the
  rule (`FalloffShare`, `weight_over`), used for edges, points and weight maps.
- Ours (FET-51): with Additive, an edge adds its share of Weight like a point does.
- Tests: `tests/edge_weight_falloff.rs` has the measured values;
  `falloff_stack_tests.rs` drags a handle with the tool open.
- Not measured: FO-Q21 in `docs/questions/falloff-stack.md`.
