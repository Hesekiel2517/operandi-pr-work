## What's new

- **Bend++** (trial, on the **Deform** tab right below **Bend**) bends in a box that fits your selection: drag a ball for how much, a ring for which way, and the box's ends for where it starts and stops.

## Build log

- Pilot of a box-driven Bend (Jason, 2026-12-29). If testers like it, Bend
  goes and this takes its name. `Tool::BendBox`, `operandi.bendBox`;
  `deformers/deform_box.rs` (the box, for other deform tools later),
  `deformers/bend_box.rs`, app `viewport/deform_box_view.rs`,
  `deformers/bend_box_panel.rs`. Tests: `bend_box`, `bend_box_tests`.
  Open points: docs/questions/bend-plus-plus.md. Placeholder icon: Bend's.
  Works in 3D only, not on UVs; no Mesh Stack version.
