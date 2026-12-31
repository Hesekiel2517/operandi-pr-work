## What's new

- **Schematic**: click a modifier or constraint node to see and change its settings in **Properties**.
- **Schematic**: an expanded modifier node shows the value of its free inputs, and you can drag or type them on the node.
- **Node graphs**: a wire turns red over a port that can't take it, and the reason shows by the pointer, also after you let go. This now works the same in every graph.
- **Schematic**: the list a wire opens on a node's **+** greys the channels that would make a loop, with the reason. A nodegraph port's wire now opens that list too.
- **Schematic**: when a nodegraph port can't feed an input, the port is no longer added looking connected. When a replacement wire is refused, the old wire stays.
- **Schematic**: a wire you let go on empty space opens the same Add list as in the other graphs, with **Nodegraph Ports** (Local, Global) first. You can also add a node with **Tab**, with **Add Node…** in the right-click menu, or into a wire by right-clicking it.
- **Mesh Stack graph**: let a selection's or falloff's wire go on empty space to pick what feeds it, new or already in the scene.
- **Schematic**: a nodegraph port now moves with the node it is wired to, also with **Arrange**.

## Build log

- NG-95, NG-221, NG-261 for rig nodes (branch ng-rig-node-values).
  `rigging/rig_node_props.rs` (the Node tab), `rigging/value_cells.rs`,
  `rig::input_setting`, `rig_schematic::value_w`. A rig node's channels now
  have units wherever they show (`channel_row::piece_kind`): offsets in
  metres, degrees and percent, on/off channels as checkboxes.
  Tests: `rig_node_props_tests.rs`. Checked by hand on a Mac,
  2026-12-31.
- NG-34, NG-143, NG-185 (same branch). `node_canvas/refusal.rs` and
  `CanvasInput::refuses` on every level; `rigging/schematic_wire_refusal.rs`;
  core `rigging/wire_loops.rs`, which `operandi.graph.canConnect` uses too.
  A folded step whose wire is refused is taken back whole
  (`SchematicView::fold`, `stack_run`); other folded steps, such as
  deleting several wires, still keep the lines that ran.
  Tests: `wire_loops_tests.rs`, `schematic_wire_refusal_tests.rs`, and
  `ng34_*` in `canvas_tests.rs`, `stack_canvas_tests.rs` and
  `stack_columns_tests.rs`. Checked by hand on a Mac,
  2026-12-31.
- NG-178, NG-185 (Sylvain's QA, 2026-12-31): `ChannelPick::other` and
  `wire_loops::Loops` grey the rows of the "+" menu, on the rig and on a
  Mesh Stack's graph; `port_lines` is the step of a nodegraph port's wire.
  A whole vector's wire is now checked for loops through its parts.
- NG-173, NG-170, NG-188, NG-189, NG-457, NG-458 on the rig
  (`rigging/schematic_add.rs`): a choice is tried on a copy of the scene, so
  only what the commands accept is listed. The port name dialog and the port
  list are gone. NG-283, NG-284: `rigging/stack_chain_add.rs`.
- NG-189a: core `rigging/graph_port_attach.rs`. A dragged node carries its
  instances (`CanvasModel::carries`), Arrange lays them out as one block,
  and unfolding a Mesh Stack moves them too.
- Not built: nodegraph ports on material and Mesh Stack graphs, which can't
  save them yet; adding into a wire that crosses a group's edge or a
  nodegraph port's own wire.
- Not built: the channel dropdown of NG-221a, and an own value for Math's A
  and B, which read 0 while unwired.
