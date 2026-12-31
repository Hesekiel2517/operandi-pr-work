## What's new

- **Bridge follows a falloff.** Its rows move towards the side where the falloff is
  weaker. Pick the falloff before or after you make the bridge, and drag its handles
  to see the rows move. It's all one undo step.

## Build log

- Bridge under a falloff (FET-10, FET-40..46; Greg, Discord 2026-12-29, branch
  bridge-falloff). `edges/bridge/bridge_falloff.rs` has the rule, used by
  polygon bridges (`bridge.rs`) and edge bridges (`bridge_runs.rs`).
  `falloff_history.rs` `reshape_live_result` reshapes the live bridge as it does
  Spike's spikes.
- Ours (FET-46): an outline with no weight takes the rings onto its own points,
  and polygons without area are left out.
- Tests: `tests/bridge_falloff.rs` has the measured places;
  `falloff_stack_tests.rs` drags a handle with Bridge open.
- Not measured: FO-Q20 in `docs/questions/falloff-stack.md`.
