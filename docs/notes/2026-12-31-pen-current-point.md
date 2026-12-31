## What's new

- **Pen** shows which point is current: it's filled, and the others are
  hollow, as in the curve tools.

## Build log

- The Pen's current point is drawn filled in the active handle colour and the
  others hollow, the curve tools' look, for every Type (#3067, branch
  pen-current-point). `viewport/view_pen_draft.rs` `draw_point`. Test:
  `the_pens_current_point_is_the_only_filled_one`. Not hand-checked.
