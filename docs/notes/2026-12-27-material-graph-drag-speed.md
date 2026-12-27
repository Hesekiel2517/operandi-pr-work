## Build log

- A MaterialX graph's text is read once per edit (J6 of the editable
  material graphs plan). `node_graph.rs` `MaterialXGraph` holds its saved
  text in a `Shared` and keeps the document, the Cycles nodes and the
  Schematic view read from it; every copy of the scene shares them, and an
  edit makes a new graph (`MaterialXGraph::with_source`). Before, one drag step
  read the graph for the layer check, the viewport, the picture list (twice,
  with every other graph in the scene) and the Schematic, which also read it
  again on every idle frame. Tests: `kept_readings_tests.rs`; numbers:
  `material_graph_drag_probe`.
