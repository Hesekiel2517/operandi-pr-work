## What's new

- **Constrain to Background** in Vector mode no longer pulls points onto the
  background before your move reaches it, and stops at the first surface it
  meets. Offset now always lifts points off the front of the surface.

## Build log

- Background constraint follows the measured rules CTO-01 to CTO-14 (#2913,
  branch claude/constraint-landing). `scene_items/background_constraint.rs`:
  Vector searches only the move itself, first hit wins (CTO-10); Offset goes
  out of the front (CTO-02) along the triangle landed on (CTO-03). BG-Q7 and
  BG-Q9 answered; BG-Q13 opened for a point already resting on the surface.
