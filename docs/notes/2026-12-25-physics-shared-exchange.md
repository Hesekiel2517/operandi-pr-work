## What's new

- **Cloth dropped on resting sand lands on it.** A sheet that fell onto a sand bed used to sink straight through to the ground. The cloth now carries the real mass of the sand it touches, so it stops on the bed like two masses meeting.
- **Cloth hit by another cloth carries that cloth's mass too**, so a heavy soft body pushing a light sheet no longer throws the sheet about as hard.

## Build log

- New test `a_sheet_dropped_on_resting_sand_lands_on_it`: a loose sheet dropped from 45 cm on a 20 cm bed. Before: on the ground (1 cm) from frame 12. After: its middle stays on the sand (0.18 m at frame 12, above 0.14 m through frame 72).
- All earlier cloth↔sand and cloth↔cloth tests pass unchanged.
- Still open: a light sheet dropped on a resting soft ball keeps the ball whole for twice as long as before, but the run still blows up after about frame 24.
