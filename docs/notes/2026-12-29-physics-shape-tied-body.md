## What's new

- **Keep Shape** on a cloth attached to a freely moving body no longer flings
  the two apart.

## Build log

- `cloth_world.rs` `keep_shape` weighs a point tied to a dynamic body with its
  share of that body, as the attachment does. Weighed as bare cloth, the hold
  pushed the body from nowhere every substep. Test:
  `a_shape_holding_sheet_does_not_push_the_body_it_is_tied_to`. Checked in a
  simulated scene of leaves on a free core, not by hand in the app. The VBD
  solver still blows up on that scene; not fixed here.
