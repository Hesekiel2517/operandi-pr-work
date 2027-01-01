## What's new

- **Bend++**: hold **Ctrl** while dragging a ring's red square to slide it in steps of 5 %, as its **Position** row does. On an end's red square it moves the end in steps of 5 % of the box.

## Build log

- Ctrl on Bend++'s red squares (Jason, 2026-12-30), the tool and the Mesh
  Stack step: `viewport/bend_box_view.rs` `bend_box_drag`. The green squares
  had it. A ring between the ends lands on multiples of 5 %; an end, which is
  always at 0 or 100 %, moves by 5 % of the box's length at the press. Tests:
  `ctrl_steps_the_red_squares_by_five_percent`,
  `ctrl_steps_a_ring_of_the_step_by_five_percent`.
