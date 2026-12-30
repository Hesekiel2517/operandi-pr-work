## What's new

- **Port names and values scale with the zoom** in every node graph, as
  the nodes and their titles do. They stopped growing at 100% before.

- **A Mesh Stack's graph has no Result node any more.** The last step is
  wired straight to the stack's mesh output. Wire an earlier step there to
  end the stack at it: the steps after it keep their order and their wires
  but are turned off, until you wire the last one again or click a step's
  eye in the Mesh Stack list.
- **Turn Off** and **Turn On** in a step's right-click menu on the graph,
  for every selected step at once. **Freeze All** is now in Base Mesh's
  menu.

## Build log

- NG-95: the 11-point limit on screen is gone from the shared card text
  (`rigging/schematic_canvas.rs` `LABEL`, `node_canvas/value_cell.rs`). The
  port pills of a compact node keep their size (NG-94). Test:
  `ng95_port_names_and_values_scale_with_the_zoom`.
- NG-467a: `MeshOp::past_end` marks the steps after the end, always the last
  ones of the chain (`operandi-core/src/meshops/stack_end.rs`, saved from the
  `stack_end` scene feature); `MeshOp::live` reads it, so evaluation, caches
  and loop checks follow. New command `operandi.meshStack.end`.
- Wiring a step to `result.mesh` used to unplug the steps it skipped; it now
  ends the stack there. Wiring a step to a later step still unplugs the
  ones between (NG-462).
- `rigging/stack_end_port.rs`: the graph keeps its `result` node for scripts;
  the tab and the frame leave it out and run its wire to their own port.
- NG-288: Freeze All and Turn Off / Turn On in `rigging/stack_menu.rs`.

- After Jason's review: a step past the end shows its eye off, and turning
  it on (`MeshStack::set_eye`) or adding a step after it with
  Add Operator moves the end there. Added on the graph, the step is off too
  and the end stays (Sylvain, 2026-12-30);
  `deformer.freeze` refuses it, as it would be lost without being baked;
  `physics_ocean::ocean_of` reads `MeshOp::live`, so an Ocean that doesn't
  run (past the end, or unplugged) floats nothing.

GUI checklist: in a Mesh Stack's tab and in the stack unfolded on a rig page,
drag an earlier step's mesh output to the stack's mesh output, then the last
one's; add a step into the last wire; Turn Off two selected steps; Freeze All
from Base Mesh; undo each.
End the stack early, then click a later step's eye in the Mesh Stack list,
and Add Operator with a later step selected; Freeze a later step (refused).
