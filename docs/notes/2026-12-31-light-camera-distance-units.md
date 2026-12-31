## What's new

- **Lights** keep the size you type or drag in **Properties**. With a
  **Default Unit** other than meters, dragging a **Width** to 1.7 m saved
  1.7 mm.
- **Lights** and **cameras** take units in their length fields (type **2 cm**)
  and show them in your **Distance Units**.

## Build log

- `channels::light_line` and `channel_row::set_line` (the Channels panel)
  wrote a stored length as a bare number, and `item.channel` reads a bare
  number in the Default Unit. Both now write the unit
  (`channels::distance_value`).
- `locator_number` and `camera_number` rows in " m" are distance fields
  (`numeric_tab::DragValue::unit`, UIC-52). Light lengths drag at 0.01 m a
  point like the other distance fields (was 0.1); camera drags are unchanged.
- Tests: `render/light_field_tests.rs`. Not hand-checked. Focal Length and
  the film sizes stay plain millimeter fields.
