# LXO import: Mesh Operations

Spec: LXO-MESH-OPERATIONS.md v2 (LMO-01 to 50, 2026-12-31) and
MERGE-SOURCES.md v2 (MMS-xx). Code: `lxo/mesh_stack_import.rs`.

- **LMO-Q01 (answered, LMO-20).** Deformers and Morph Influences share the
  operations' list and run in that mixed order. Morph Influences take their
  place in it. Push, Bend and General Influence are still listed as left out.
- **LMO-Q02 (answered, LMO-10).** A switched-off operation is only `enable` = 0.
- **LMO-Q03 (open).** Selection operations on a step (`selops`): Select by
  Index keeps its picks in a data block (LMO-50, first look). Points, edges,
  ranges and the order of several rows are open.
  Until then the step comes in switched off and the report counts it.
- **LMO-Q04 (open).** Falloffs on a step (`tool`): their order and what they
  store. Same as above meanwhile.
- **LMO-Q05 (open).** Which operations keep data outside plain settings
  (profiles, Loop Slice positions, pen points)? Only plain settings, the
  measured links and Merge Hierarchy's tag are read.
- **LMO-Q06 (open).** Operations in scenes from version 10 and older: the older
  reader still leaves out a mesh that has them.
- **LMO-Q07 (open).** Merge Meshes' Mesh Layer (`filterIdent`) and groups as
  sources (MMS-20, MMS-42) are measured but wait for the step itself to have
  them (#3034). They are listed as left out.
- **LMO-Q08 (open).** What the start value is worth when Operandi's own
  differs: the operation's record repeats every setting, and that is used when
  no action list has it (LMO-05).
- **LMO-Q09 (open).** A folder inside another, a folder with operations of two
  meshes, and other containers (Normalizing Folder, Weight Container). Until
  it's measured, mesh operations in one come in switched off and the report
  counts them; Morph Influences in one stay at the end of the stack, as before.
