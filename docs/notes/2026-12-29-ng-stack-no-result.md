## What's new

- **Port names and values scale with the zoom** in every node graph, as
  the nodes and their titles do. They stopped growing at 100% before.

## Build log

- NG-95: the 11-point limit on screen is gone from the shared card text
  (`rigging/schematic_canvas.rs` `LABEL`, `node_canvas/value_cell.rs`). The
  port pills of a compact node keep their size (NG-94). Test:
  `ng95_port_names_and_values_scale_with_the_zoom`.
- The reference mockup shows a Mesh Stack without its Result node: a step
  is wired straight to the right column's `mesh` port (NG-467). Wiring an
  earlier step there turns the later ones off and keeps their order and
  wires (mockup note S25). Not in the app yet.
