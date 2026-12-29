## What's new

- **Rotate** in the UV view turns with a plain left or right drag when you
  start away from its ring. You no longer have to go round in a circle. The
  ring itself still follows the mouse round.
- **Solid Sketch**'s rotate rings turn with a plain left or right drag too.

## Build log

- ROS-02 (measured): off the ring, 0.1 degrees per point, left and right only,
  right = clockwise. `uv_view.rs` `uv_drag_params`. Ctrl still turns in steps
  of Rotation Snap Angle there (kept as it was; not measured). A press on the
  small centre square counts as off the ring, as it did before. Transform's
  ring and Rotate's own ring are unchanged. Test:
  `uv_rotate_off_its_ring_takes_a_straight_drag`. Not hand-checked.
- ROS-03 (measured): Solid Sketch's rotate rings, 0.01 radians per point, left
  and right only. `solid_sketch_ui.rs` `SketchGrab::Ring`. The red and green
  rings' direction isn't measured: docs/questions/solid-sketch-rings.md. Test:
  `rotate_rings_turn_with_left_right_drags`. Not hand-checked.
