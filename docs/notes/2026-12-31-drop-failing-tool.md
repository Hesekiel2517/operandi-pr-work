## What's new

- **Twist Bevel** can always be closed. With nothing selected and **Group
  Polygons** on, a closed mesh can't be bevelled, and the tool then refused
  **Q** and **Esc** until the option was turned off (#3082).

## Build log

- A live tool that never drew can be dropped (#3082, branch
  drop-failing-tool). Drop first goes back to the tool's last good values;
  here even the starting values are refused, so it stayed stuck. When the
  scene is still the tool's starting scene, the error is let go and Drop
  closes the tool with no undo step. The core's own refusal is unchanged.
  `tools/live_fields.rs` `forget_error_of_undrawn_tool`. Tests:
  `a_twist_bevel_that_never_drew_can_be_dropped`,
  `a_refused_change_keeps_the_last_good_twist_bevel`.
