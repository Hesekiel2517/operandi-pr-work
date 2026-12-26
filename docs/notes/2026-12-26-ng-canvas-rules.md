## What's new

- In the **Schematic**, a channel can be an input and an output of the same
  node at once.
- Nodes you drag come in front of the others, with their wires and ports.
- A selected wire keeps its colour and gets a band of the highlight colour.
- One click on a node's go-in mark opens its group, Mesh Stack or material
  level. Double-clicking a node only expands it, and never opens anything.
- An open group's frame always holds the frames inside it, title included.
- The wires of nodegraph ports can be selected, bent, cut and deleted like
  any other wire.
- Wires in a Mesh Stack's graph and a tool preset's graph take elbows, as
  the rig's do: double-click to add or remove one, drag, Delete.
- A wire dragged out of a **+** menu starts at the port it will make on the
  node, and letting it go on empty space changes nothing. While you drag a
  wire, the nearest node keeps its **+** buttons shown, steps inside an
  unfolded Mesh Stack included.
- Expanded nodes have one row per channel, with its value in the middle.
  Drag the value or click it to type, right in the node. Only a value
  driven by a wire can't be changed there. Tool presets' graphs too.

## Build log

- Node graph canvas rules, lots 1 to 7 of the implementation plan
  (Sylvain, 2026-12-26; #1283, branch ng-canvas-rules). The rules' wording
  is on branch ng-mockup-ref (`docs/design/node-graph/`).
- Lot 1, NG-132 and NG-76b: `node_canvas/lift.rs`, `paint.rs` `BAND_EXTRA`.
- Lot 2, NG-17b: `rig_node_maps.rs`; `operandi.graph.map` takes `side:` with
  `as:none`.
- Lot 3, NG-76a, NG-153, NG-127f: `gesture.rs` `clicks`,
  `schematic_groups.rs` `refit`, `graph_group_arrange.rs`. The go-in mark
  opens on one click on the material board too (shared canvas).
- Lot 4, NG-130c: `graph_ports.rs` (`operandi.graph.ngPortUnfeed`),
  `schematic_ng_ports.rs`, `schematic_select.rs`, `schematic_elbows_ui.rs`.
- Lot 5, NG-130c and NG-135c: `node_canvas/elbow_edit.rs` (the gesture,
  shared), `rigging/stack_elbows.rs`, `preset_canvas.rs`; core
  `MeshStack::elbows` (scene feature `stack_elbows`), `ToolPreset::elbows`,
  `operandi.graph.wireElbows level:stack:<item>`.
- Lot 6, NG-178b and NG-178d: `schematic_menu_wire.rs`, `gesture.rs`
  `wire_near`, `stack_ports.rs` `StackPlus`.
- Lot 7, NG-90, NG-91, NG-94, NG-95: core `node_rows.rs`,
  `rig_schematic::Node::value_w`; app `node_canvas/value_cell.rs`,
  `rigging/value_cells.rs`. The canvas's "+" fan now stays up while the
  pointer is over a value cell.
- Tool presets' rows have the same cells: `rigging/preset_values.rs`. The
  popup stays on the row's port, for Exposed.
- Lot 7 leaves out: the status light and mini-slider arrows of NG-95, a mesh output's
  polygon count, and rig piece nodes' values. A group's bank ports keep
  their whole label ("Sphere pos.Z"), where NG-94 shortens it.
- Not built: the expanded node is still one per session, not saved per page,
  and a compact Mesh Stack level has no double-click expand (NG-76a).
  Not hand-checked.
