# Right button with a modeling tool picked

- **RCT-Q01 (open).** Does a right-click also start the other tools that wait
  for a click (Shear, Bulge, Vortex, Twist, Soft Move, the copy tools)? Only
  Bend and Taper are measured (RCT-06), so only they do; with the others a
  right-click still does nothing (`viewport/right_press_center.rs`,
  2026-12-29).
- **RCT-Q02 (open).** What does a right *drag* do with Extrude, Edge Extend,
  Smooth Shift, Thicken, Push, Bend and Taper? It couldn't be measured. It
  stays what it was.
