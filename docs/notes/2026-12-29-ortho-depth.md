## What's new

- The **Orthographic** view and the flat views draw small objects cleanly:
  edges and faces hidden behind others no longer show through on things a
  few millimetres wide.

## Build log

- Orthographic depth always reached 1 km either side of the orbit centre, so
  surfaces under about 0.1 mm apart in depth mixed (Jason's 15 mm die, branch
  ortho-depth, on top of #2900). While a view draws, `Camera::depth_reach`
  now follows what it shows (`viewport/depth_span.rs`), never past the old
  reach. Picking and projecting keep the old slab (`Camera::ortho_slab`).
- The old reach stays from about 7 m of view distance up, with over 2,000
  items, things spread over a few hundred metres, volumes, splats, simulated points, kit
  items, copies drawn as boxes, onion skins, and Storm or Cycles pictures.
- Tests: `viewport/depth_span_tests.rs`. Not hand-checked, not run on Metal.
