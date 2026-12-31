## What's new

- **LXO scenes keep their Mesh Operations.** They come in as steps of the
  mesh's Mesh Stack, in order, with their names, settings, keys and linked
  meshes, ready to edit. Before, only the Base Mesh came in. Selections and
  falloffs on them don't come in yet: those steps are switched off and the
  import report names them.

## Build log

- LXO import of Mesh Operations (LMO-01..09, MMS-60, branch
  lxo-mesh-operations). `lxo/mesh_stack_import.rs` makes the steps and
  `lxo/mesh_op_words.rs` holds the choices' words; most settings match by
  name through the op table, so a new op with the reference's names needs
  nothing here. Operations saved as several items are in `RECIPES`. Tests:
  `tests/lxo_mesh_operations.rs`, with one measured scene (42 points). Open:
  selections, falloffs, deformers in the order, Mesh Layer, older formats
  (docs/questions/lxo-mesh-operations.md). Not checked by hand.
