## What's new

- **Bend**: drag its ring left or right to bend, in 3D and UV views. You no
  longer have to follow the ring round with the mouse.
- **Bend**: in a 3D view, a drag that starts away from the handles puts the
  center there and bends in one go. A bend you already made stays, and the new
  one starts from 0.

## Build log

- Bend's ring follows the sideways distance from the press, 0.005 radians a
  pixel, in both views (BRD-01..10, branch bend-ring-drag).
  `viewport/bend_view.rs` `bend_ring_degrees`. Tests:
  `bend_ring_follows_a_sideways_drag`,
  `uv_bend_ring_spine_and_centre_drag_in_uv`.
- A press off the handles bends with the same drag and keeps the bend before
  it as its own undo step, so Cancel only takes back the newest (BRD-20/21).
  `editor/context.rs` `keep_bend`. Tests: `the_press_that_starts_bend_also_bends`,
  `a_click_keeps_the_bend_and_starts_a_new_one`. This changes what
  `Command::ToolClick` does to a bend in progress. Open:
  docs/questions/bend-ring-drag.md. Not hand-checked.
