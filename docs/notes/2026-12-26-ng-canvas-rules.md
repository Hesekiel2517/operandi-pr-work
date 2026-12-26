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
- A wire dragged out of a **+** menu starts at the port it will make on the
  node, and letting it go on empty space changes nothing. While you drag a
  wire, the nearest node keeps its **+** buttons shown, steps inside an
  unfolded Mesh Stack included.

## Build log

- Node graph canvas rules, lots 1 to 4 and 6 of the implementation plan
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
- Lot 6, NG-178b and NG-178d: `schematic_menu_wire.rs`, `gesture.rs`
  `wire_near`, `stack_ports.rs` `StackPlus`.
- Not built: the expanded node is still one per session, not saved per page,
  and a compact Mesh Stack level has no double-click expand (NG-76a).
  Not hand-checked.
