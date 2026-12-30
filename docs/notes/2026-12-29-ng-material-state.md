## What's new

- **A material graph in the Schematic says what state it's in**, on a line
  above it: why it can only be looked at, which node stops it from
  rendering, and how many layers share it.
- **Make Unique** on that line gives one layer its own copy of a shared
  graph, so editing it leaves the others alone.

## Build log

- NG-311f, step S4 of the material graphs (#2727, branch ng-material-state):
  `rigging/material_state.rs`; the red and locked looks in
  `nodes/material_level.rs`. The lit read-only line is shared with tool
  presets (`nodes/state_banner.rs`).
- A view opened from a layer now follows it when its graph changes
  (`material_follow_layer`), in the same tab, undo and redo included.
- The trail said "Read only" on every Node Material graph, though they
  have been editable since S1; it now says so only when it's true.
- Tests: `rigging/material_state_tests.rs`.

GUI checklist: duplicate a Node Material layer and open its graph; change a
value, Make Unique, change it again, undo both; open a Blender-style graph and
drag a node; open a graph with a node that can't be rendered, Show and Next.
Samples, in `fixtures/material-graph/`: `painted-wood.mtlx`,
`blender-style.opscene` (read only), `not-rendering.opscene`.
