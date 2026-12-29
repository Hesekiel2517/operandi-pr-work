## What's new

- **Wireframe Opacity** starts at 20% in new views (it was 70%), and meshes
  you aren't working on start in **Wireframe**.
- Switching between **Quality** and **Performance** keeps the look you gave
  the inactive meshes and your **Wireframe Opacity**.

## Build log

- Wireframe defaults (Jason 2026-12-29, branch wireframe-defaults):
  `view_display.rs` `WIRE_OPACITY`, `new_view_display` for the inactive style.
  Quality and Performance set no inactive group; `Applied::own` remembers the
  user's look while another preset covers it. Hidden Line keeps 70%. Over a
  Cycles or Storm picture a Wireframe group's wire follows its opacity
  (`wire_group_over_picture`). Tests: `own_look_tests.rs`. Saved looks and
  layouts aren't converted. Not hand-checked, no speed numbers.
