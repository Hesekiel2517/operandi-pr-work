## What's new

- **USD and MaterialX export** write a **Node Material** layer mixed with the
  layers under it, instead of leaving it out. Glass, Diffuse, Mix Shader and
  most texture nodes in it now go out as standard MaterialX.

## Build log

- Graph layers in the tree's standard MaterialX (branch mtlx-graph-layers):
  `materialx/from_cycles/` (Blender graphs), `graph_surface.rs` (MaterialX
  graphs), `tree_graph_layer.rs` (`lay_over`, called by
  `tree_standard::document_with`). Tests: `from_cycles/tests.rs`,
  `tree_graph_layer_tests.rs`, `a_half_covering_graph_goes_out_mixed`.
  Mapping's rotation now turns the right way in other programs. Not checked
  in a Hydra renderer, and the tests behind the `usd` feature weren't run.
