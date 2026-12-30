## What's new

- **Soft bodies that hit each other fast stay whole.** A soft ball made with Make Soft Body and dropped 1 m onto another crumpled into it, and both turned inside out. Now they dent and bounce apart, also from 4 m and with five balls in a heap. What starts inside a closed cloth stays inside.

## Build log

- Cause: after each slice, a point that seemed to have changed sides of its nearest triangle was put back across it. On a folded closed skin the nearest triangle can't tell the sides, so points were put into the other ball and pushed further in from there.
- Closed cloths now have their own check (`cloth_inside.rs`): a ray counts whether a point is inside, at the slice's start and end, and one that changed goes back through the nearest place on the skin, shared by the masses. Open cloth keeps the old check.
- The push a cloth hands to another now counts only from a heavier cloth, in full from twice as heavy. Between equals the shared contact settles the meeting, and the push added energy.
- New tests: two balls from 1 m, from 2 m dead centre, five in a heap, a ball inside a ball, and the inside test itself. The hammock, heavy box and sheet-on-ball tests pass unchanged.
