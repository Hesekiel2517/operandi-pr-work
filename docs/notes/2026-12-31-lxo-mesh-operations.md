## What's new

- **LXO scenes keep their Mesh Operations.** They come in as steps of the
  mesh's Mesh Stack, in the order they run, with their names, settings, keys
  and linked meshes, ready to edit. Before, only the Base Mesh came in. Morph
  Influences now keep their place between them instead of going last. Selections and
  falloffs on them don't come in yet: those steps are switched off and the
  import report names them.

## Build log

- LXO import of Mesh Operations (LMO-01..42, MMS-60, branch
  lxo-mesh-operations). `lxo/mesh_stack_import.rs` makes the steps and
  `lxo/mesh_op_words.rs` holds the choices' words; most settings match by
  name through the op table, so a new op with the reference's names needs
  nothing here. Operations saved as several items are in `RECIPES`. Tests:
  `tests/lxo_mesh_operations.rs`, with nine finished meshes measured in the
  reference (a rearranged stack, a folder switched off, Mirror, both arrays).
  Angles are rounded to 32 bits in the file: a full turn is put back to exactly
  one, or a Radial Array doesn't close. Open: selections, falloffs, other
  deformers, nested or shared folders, Mesh Layer, older formats
  (docs/questions/lxo-mesh-operations.md). Not checked by hand.
