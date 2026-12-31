## What's new

- **LXO scenes with folders in their Mesh Operations** come in right however
  the folders are nested, and when one folder holds operations of several
  meshes. Those steps used to come in switched off.

## Build log

- LXO import, folders in the operations' list (LMO-34 to 37, branch
  lxo-mesh-operations-2). `List` in `lxo/mesh_stack_import.rs` walks the list
  once, highest row first, going into each folder where it stands. An operation
  runs only if every Deform Folder above it is on; a Normalizing Folder's
  switch stops only its deformers. Test: `folders_match_the_measured_points`,
  whose scenes and points were measured in the reference. Open: Weight
  Container, and averaging Morph Influences in a Normalizing Folder (listed in
  the import report). Not checked by hand.
