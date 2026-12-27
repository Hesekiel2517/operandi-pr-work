## Build log

- J5b of the editable material graphs plan (branch
  graph-image-surface-nodes, on graph-lossless-save).
  `nodes/graph_add_list.rs` is the list of nodes that can be added to a Node
  Material's graph: the material board's list plus OpenPBR Surface, Image,
  Tiled Image and Normal Map. `starting_inputs` gives a new picture node its
  empty `file`. `graph_add_list_tests.rs` checks that every entry is a
  standard MaterialX node and draws in Cycles and the 3D view. Nothing in the
  app reads the list until the graph's add step (J4) lands.
