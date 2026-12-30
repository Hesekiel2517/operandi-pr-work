## What's new

- **Falloff**: editing the **Curve** graph now updates your last **Move**,
  **Rotate** or **Scale** right away, as the other **Shape** choices do.

## Build log

- Greg's report (branch falloff-curve-live). A tool Curve is saved in the
  scene, and `reapply_transform_falloff` (#741) finds the last drag by
  comparing scenes, so the first Curve edit made every later one miss it.
  `falloff_curve_commands.rs` `carry_tool_curves` keeps them in step. Test:
  `live_falloff_curve_graph_reapplies_the_last_drag`. Not hand-checked.
