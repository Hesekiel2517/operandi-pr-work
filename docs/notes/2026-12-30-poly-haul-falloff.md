## What's new

- **Poly Haul follows a falloff.** Extrude, Offset and Bevel go less far where the
  falloff is weaker. Pick the falloff before or after you haul, and drag its handles
  to see the corners follow. The other modes work as usual and ignore it.

## Build log

- Poly Haul under a falloff (FET-56..61; Greg, Discord 2026-12-29, branch
  poly-haul-falloff, on top of weights-falloff). `deformers/poly_haul_falloff.rs`
  has the rule: a corner of weight 0 is joined back to its old point.
- Ours: Bevel joins such corners too, where the reference stacks two points
  (FET-58); with no weight at all nothing changes, where the reference deletes the
  polygon in Extrude and Offset (FET-59).
- Tests: `tests/poly_haul_falloff.rs` has the measured shapes;
  `falloff_stack_tests.rs` drags a handle with the tool open.
- Not measured: FO-Q22 in `docs/questions/falloff-stack.md`.
