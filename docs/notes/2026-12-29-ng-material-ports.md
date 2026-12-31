## What's new

- **A material graph's inputs and outputs are columns at the canvas's
  edges**, as inside a rig group and in a Mesh Stack's tab. Inside a group,
  its inputs are on the left and its outputs on the right; at the top of a
  graph, the right column is the material output. They stay in place as you
  pan, and take wires like any other port.
- **Tab opens the Add list** with the pointer over a material graph, a Mesh
  Stack or a tool preset's graph. With the default keys, it toggled
  subdivision instead.
- **A tool preset's graph has the same Add list** as the other graphs, with
  a search field, in place of its own small menu.
- **On a Mesh Stack's selection, falloff and value wires**, adding a step
  now says why none fits, where the whole list opened before.
- **The Preset node's text stays inside the node** in a tool preset's graph.

## Build log

- NG-272, for Node Material graphs (`nodes/material_columns.rs`). Only the
  drawing changes: core's level, its commands and what is saved still name
  `level:input` and `level:output`.
- The column and bank sizes moved from `rigging/stack_frames.rs` to
  `nodes/schematic_banks.rs`, shared with the Mesh Stack's columns.
- The material output lists every input it has, wired or not.
- Adding a node on a wire that none fits says why by the pointer, not only
  in the status line.
- Not done here: a Material Group's own board, which isn't on the shared
  level yet.
- Tab over a graph: `take_add_key` (`nodes/schematic_add_key.rs`) takes the
  press the app holds back for the bound shortcut. Elsewhere it is unchanged.
