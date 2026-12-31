## What's new

- **Falloff**: with a **Linear** or **Radial** falloff on, dragging a **Move**,
  **Rotate**, **Scale** or **Transform** handle again carries on from the last
  drag. Dragging back takes the mesh back to where it started.
- Switching the falloff off leaves the mesh as it is.

## Build log

- Jason and Greg's report; measured rules FSD-01 to 35 (branch
  falloff-second-drag). A fresh drag took its weights at the moved points.
  `transforms/transform_repeat.rs` `next_drag_adds_up` is the one place that
  decides when the total goes on, `end_transform_total` ends it (FSD-20, 23,
  27). A second ring turns about its fixed axis (FSD-08, `turned_further`).
  A still click no longer leaves an empty undo step
  (`forget_unmoved_continue`, Shift+click too). Tests: `fsd_*` in
  `ctrl_constrain_tests.rs`. Not hand-checked.
- Still starts fresh: no falloff (FSD-06 says the amount goes on for Move; the
  mesh is the same either way), other falloffs, stacked falloffs, tool
  presets, Rotate's free drag, Ctrl drags, items and UVs. A Curve edited
  between drags stays saved (`resume`; includes PR #2925). No refit when a step ends (FSD-26): Linear and Radial
  aren't placed by the program here.
