## What's new

- **A light sheet dropped on a soft body stays on it.** Two cloths that meet now share each contact by their weights after every slice: point and triangle move apart and lose their closing speed together, with friction. Before, each cloth met the other as a wall and the push came back a slice late, so a light sheet on a resting soft ball buzzed and slid off within a second.
- The **pushedX/Y/Z** values are no longer set by cloth meeting cloth (they stay 0).

## Build log

- New test `a_light_sheet_dropped_on_a_soft_ball_stays_on_it`: sheet 0.3 kg/m² (VBD) dropped from 45 cm on a Keep Shape ball (4 kg/m²). Before: the sheet slid off by frame 21 (with the old push hand-over) or crushed the ball (with none). After: its middle stays above 0.28 m through frame 72, no point gets into the ball, the ball keeps 99 % of its volume.
- All earlier cloth↔cloth tests (hammock, five thrown balls, two balls bounce, Meet Cloths switch, order, resume) pass unchanged.
