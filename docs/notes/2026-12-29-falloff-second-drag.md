## What's new

- **Falloff**: with **Move** and a **Linear** falloff on, a second drag of the
  handle carries on from the first. Dragging back takes the mesh back to where
  it started.

## Build log

- Jason and Greg's report; measured rule FSD-01 to 05 (branch
  falloff-second-drag). A fresh drag took its weights at the moved points.
  `transforms/transform_repeat.rs` `next_drag_adds_up` decides when the total
  goes on; Rotate, Scale, other falloffs and presses off the handle still
  start fresh until they are measured (FSD-Q1, FSD-Q2). A still click after
  Shift or this rule no longer leaves an empty undo step
  (`forget_unmoved_continue`). Tests: `fsd_*` in `ctrl_constrain_tests.rs`.
  Not hand-checked.
