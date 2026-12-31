## What's new

- **Schematic**: click a modifier or constraint node to see and change its settings in **Properties**.
- **Schematic**: an expanded modifier node shows the value of its free inputs, and you can drag or type them on the node.
- **Node graphs**: a wire turns red over a port that can't take it, and the reason shows by the pointer, also after you let go. This now works the same in every graph.
- **Schematic**: the list a wire opens on a node's **+** greys the channels that would make a loop, with the reason. A nodegraph port's wire now opens that list too.
- **Schematic**: when a nodegraph port can't feed an input, the port is no longer added looking connected. When a replacement wire is refused, the old wire stays.

## Build log

- NG-95, NG-221, NG-261 for rig nodes (branch ng-rig-node-values).
  `rigging/rig_node_props.rs` (the Node tab), `rigging/value_cells.rs`,
  `rig::input_setting`, `rig_schematic::value_w`. A rig node's channels now
  have units wherever they show (`channel_row::piece_kind`): offsets in
  metres, degrees and percent, on/off channels as checkboxes.
  Tests: `rig_node_props_tests.rs`. Not hand-checked.
- NG-34, NG-143, NG-185 (same branch). `node_canvas/refusal.rs` and
  `CanvasInput::refuses` on every level; `rigging/schematic_wire_refusal.rs`;
  core `rigging/wire_loops.rs`, which `operandi.graph.canConnect` uses too.
  A folded step whose wire is refused is taken back whole
  (`SchematicView::fold`, `stack_run`); other folded steps, such as
  deleting several wires, still keep the lines that ran.
  Tests: `wire_loops_tests.rs`, `schematic_wire_refusal_tests.rs`, and
  `ng34_*` in `canvas_tests.rs`, `stack_canvas_tests.rs` and
  `stack_columns_tests.rs`. Not hand-checked.
- NG-178, NG-185 (Sylvain's QA, 2026-12-31): `ChannelPick::other` and
  `wire_loops::Loops` grey the rows of the "+" menu, on the rig and on a
  Mesh Stack's graph; `port_lines` is the step of a nodegraph port's wire.
  A whole vector's wire is now checked for loops through its parts.
- Not built: the channel dropdown of NG-221a, and an own value for Math's A
  and B, which read 0 while unwired.
