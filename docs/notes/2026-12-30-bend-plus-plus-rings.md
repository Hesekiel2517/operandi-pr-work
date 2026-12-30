## What's new

- **Bend++** has rings along a curve up its middle: each one makes the mesh wider, narrower or twisted where it sits. Double-click the curve to add one. Dragging the curve moves the whole box, and a click on the mesh sets where the bend starts.
- **Bend++** shows only what you need: a ring's arrow and green square appear on the current ring and the one you point at, and **Show Box** (off to start with) draws the box's outline.
- Four new tips show how to bend, taper, twist and bulge with **Bend++**.

## Build log

- Bend++ rings (Jason, 2026-12-30), on top of the pilot (#2958).
  `deformers/bend_rings.rs`: rings and the blend between them (a
  monotone cubic, so it never goes past a ring's value);
  `BendBoxOptions::placer` shapes first, then bends. Past the start
  nothing changes (Limited mode). The app half of `deform_box_view.rs`
  that was Bend++'s own is now `bend_box_view.rs`. Middle and right
  drags are in `factory-hauls.toml`. Rings and their values start fresh
  each time, Blend is remembered. Rings size and twist only: a Bend per
  ring was built (4275792ea) and taken out the same day, too fiddly
  (Jason); the end rings already say where the bend starts and stops.
  Tests: `bend_rings`, `bend_box`, `bend_box_tests`. A ring's handles
  show on the current ring and the one last pointed at, kept while the
  pointer is in or near it (`ring_pointed_at`).
