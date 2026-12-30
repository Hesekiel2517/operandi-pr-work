# Mode buttons with a tool on

LSW-26 to LSW-39 say what a click on a mode's button does with an open tool
(`mode_button.rs`).

- **LSW-Q4 (open).** Tools that ours can't start in the new mode (in Items:
  Extrude, Inset, Push, Bend, Edge Extend, the vertex tools): what do
  they work on there? Until it's measured they are dropped, as before.
- **LSW-Q5 (open).** Loop Slice dragged in Items mode slices the whole mesh in
  the reference (LSW-26). Ours stays on and slices the ring of the edge you
  press, as in the other modes.
- **Known difference (LSW-34).** The reference's fields keep the last numbers
  after the click; ours go back to the tool's starting amounts, as whenever a
  tool starts, because our first click applies what the fields say.
