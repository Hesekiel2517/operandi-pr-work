## What's new

- **Primitive Slice** has handles: drag the sides or corners to size the
  shape and the middle or its arrows to move it. Pressing anywhere else moves
  the shape there instead of starting a new one.

## Build log

- Primitive Slice handles as measured, PSH-01 to PSH-23, PSH-30 and PSH-50
  (#2906, branch claude/primitive-slice-handles). What a drag does:
  `slicing/primitive_slice_handles.rs`; the view:
  `view/primitive_slice_handles.rs`. Keep Aspect left the panel (Preset
  only). Not built: Corner Handles (PSH-21) and Show Rotate Handles (PSH-Q1).
