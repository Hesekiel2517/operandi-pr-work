## What's new

- **Boolean** can repair messy meshes before it cuts. When it refuses one,
  press **Close Holes and Retry**, or turn on **Close Holes** in its options
  or in the Mesh Stack step.

## Build log

- Close Holes (BOOL-19, branch boolean-close-holes; Jason said yes 12-29).
  `slicing/boolean_repair.rs` repairs copies of the inputs, only when the cut
  would be refused: joins points on open edges, drops doubled polygons, turns
  flipped ones, patches holes, turns inside-out pieces.
- The spec has the button run the cleanup and hole-fill commands as an undo
  step of its own. There is no hole-fill command, and the drivers must stay
  untouched, so the repair is part of the Boolean's own step.
- Our choices: points within a millionth of the mesh's size are in the same
  place; patches have no UVs; a sheet stays refused, since cutting would lose
  it. Weights and colors that differ at joined points go to the corners;
  a morph keeps the first point's value.
- `poly.boolean closeHoles:true`; saved in a step only when on
  (`boolean_close_holes.feature`). `meshop.set` now takes any value the
  operation has a row for, also one that isn't saved yet.
- Tests: `boolean_close_holes.rs`, `close_holes_and_retry_cuts_and_undoes_in_one_step`.
