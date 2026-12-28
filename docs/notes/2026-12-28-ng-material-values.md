## What's new

- **Values in a Node Material's graph can be changed**, in its nodes and in
  the panel on the right, and the picture follows. Drag or type a number,
  click a colour's swatch for the color picker, or open a colour or a vector
  with **▸** to change one part. A drag is one undo step, and **Esc** puts
  the old value back.
- An input left at its default can be given a value in the panel on the
  right, and **Reset to Default** puts the default back.

## Build log

- Material graphs step S2 (#2725; NG-311c): `nodes/material_rows.rs` says
  what each row shows, `rigging/material_values.rs` draws the fields and runs
  core's `GraphEdit::SetValue` with a drag's `Start` and `Continue`, and
  `CancelGraphDrag` on Esc.
- `split_ports::arrow` and `colour_field::swatch` are shared pieces: the
  rig's ▸ and a colour's swatch without its numbers.
- A colour's row shows its swatch, an exception to NG-95 and NG-120
  (Sylvain, 2026-12-28).
