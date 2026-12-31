# LXO import: Mesh Operations

Spec: LXO-MESH-OPERATIONS.md v1 (LMO-01 to 09, 2026-12-31) and
MERGE-SOURCES.md v2 (MMS-xx). Code: `lxo/mesh_stack_import.rs`.

- **LMO-Q01 (open).** Do deformers and Morph Influences share the operations'
  order numbers? Until it's measured, Morph Influences stay at the end of the
  stack, as before, and other deformers are listed as left out.
- **LMO-Q02 (open).** Is a switched-off operation only `enable` = 0? That is
  how it is read now, from the setting's own name in TYPE-IDS.md.
- **LMO-Q03 (open).** Selection operations on a step (`selops`): where Select
  by Index keeps its numbers, how edges are named, the order of several rows.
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
