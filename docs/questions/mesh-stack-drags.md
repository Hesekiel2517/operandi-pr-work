# Dragging a Mesh Stack operation's numbers in the view (#2914)

- **MSH-Q5 (open).** Real right and middle drags weren't tried in the
  reference; only which numbers they change is certain. Ours work like the
  left ones.
- **MSH-Q6 (open).** W with an operation picked (MSH-25: the drags stay on
  and nothing moves). Do Rotate, Scale and other tools stay off as well, and
  the toolbar's Move? Until that is measured every tool still starts, as
  today, and has the drags until it is dropped (`items/mesh_op_drag.rs`).
- **MSH-Q7 (open).** Which starting drags belong to Curve Extrude, Curve
  Clone, Curve Slice, Pen Clone, Pen Slice, Radial Sweep and Primitive Slice?
  The list has the parts (Path Generator, Sweep Effector, Slice Effector ...)
  and some parts want the same button. They start without any.
- **MSH-Q8 (open).** Mesh Stack falloffs have a list too (12 of them). Ours
  don't haul yet: with a falloff row picked the view works as before.
