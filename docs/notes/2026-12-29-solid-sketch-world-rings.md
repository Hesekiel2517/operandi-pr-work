## What's new

- **Solid Sketch**'s rotate rings stay lined up with the world's axes, so the
  red, green and blue rings always turn the node about X, Y and Z.

## Build log

- ROS-03 (measured, Auto Align off): `solid_sketch_ui.rs`
  `sketch_ring_frame`. With Auto Align on, and as plain size guides, the rings
  follow the node as before (docs/questions/solid-sketch-rings.md). Test:
  `rotate_rings_stay_on_the_world_axes`. Not hand-checked.
