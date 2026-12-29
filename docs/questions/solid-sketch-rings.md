# Solid Sketch: the rotate rings

- **ROS-Q01 (answered 2026-12-29, ROS-03).** Right turns plus about the world
  axis of the ring's color, on all three rings.
- **ROS-Q02 (answered 2026-12-29, ROS-03).** It's the same from the back and
  at other zooms.
- **ROS-Q03 (open).** With **Auto Align** on, do the rings lie along the
  world's axes too? Until it's measured they follow the node's own frame
  (`solid_sketch_ui.rs` `sketch_ring_frame`).
- **ROS-Q04 (open).** How big are the rings on a node that faces another way
  than the world's axes? Ours reach as far as the node does along each world
  axis, times the same margin as before.
