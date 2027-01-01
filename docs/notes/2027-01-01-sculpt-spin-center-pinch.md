## What's new

- **Center Pinch** pulls in the points that started under the brush, and no
  longer sweeps others along. A click without moving does nothing.

## Build log

- SPN-06, SPN-07 (branch sculpt-spin-center-pinch, on top of
  sculpt-clay-build-up). One pointer move takes a point 0.4 x Offset Amount x
  the tip weight now x the tip weight at its place at the press of the way to the
  spot (`sculpt.rs` `center_pinch_moves`). Tangent Pinch is unchanged. Tests:
  `tests/sculpt_center_pinch.rs`, the spec's numbers within 2 %. Open:
  `docs/questions/sculpt-spin-center-pinch.md`. Not hand-checked.
