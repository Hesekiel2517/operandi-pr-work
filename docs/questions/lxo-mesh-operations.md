# LXO import: Mesh Operations

Spec: LXO-MESH-OPERATIONS.md v7.4 (LMO-01 to 123, 2026-12-31) and
MERGE-SOURCES.md v2 (MMS-xx). Code: `lxo/mesh_stack_import.rs`.

- **LMO-Q01 (answered, LMO-20).** Deformers and Morph Influences share the
  operations' list and run in that mixed order. Morph Influences,
  Push and Bend take their place in it (`mesh_op_deformer_import.rs`).
- **LMO-Q02 (answered, LMO-10).** A switched-off operation is only `enable` = 0.
- **LMO-Q03 (answered, LMO-50 to 59, 102 to 109).** Selection operations on a
  step: built in `mesh_op_selection_import.rs`. Two points of Select Coplanar
  aren't measured and are Operandi's own choice: one start polygon has to fit
  both Angle and Range, and one shared point counts as touching.
- **LMO-Q04 (answered, LMO-60 to 63, 90 to 101).** Falloffs on a step: built in
  `mesh_op_falloff_import.rs`. Not measured: a changed gradient, and the types
  of LMO-101. Their steps come in switched off.
- **LMO-Q05 (answered, LMO-110 to 123).** Profiles, filled lists, linked
  settings and clone sources are measured; not built yet.
- **LMO-Q06 (open).** Operations in scenes from version 10 and older: the older
  reader still leaves out a mesh that has them.
- **LMO-Q07 (answered, MMS-20, MMS-42).** Mesh Layer comes in. A group as a
  source becomes its member meshes, as File > Import has no item groups.
- **LMO-Q08 (open).** What the start value is worth when Operandi's own
  differs: the operation's record repeats every setting, and that is used when
  no action list has it (LMO-05).
- **LMO-Q09 (answered in part, LMO-34 to 37).** Folders in folders and shared
  by several meshes are measured and built. Open: a Weight Container (mesh
  operations in one come in switched off and are counted) and how a Normalizing
  Folder averages deformers of different weights. Its Morph Influences add up
  here, and the report says so.
- **LMO-Q10 (open).** Under a falloff: what Polygon Bevel does at corners whose
  weight is 0, and Radial's Power and Gaussian decay, which never reach 0.
- **LMO-Q11 (open).** Push on a polygon that isn't flat: which way a point goes.
  With a distance of 0.1 ours ends up to 0.03 away. Also a Morph Influence
  above a Polygon Bevel: the new points' heights add up to 30.5 here and 31.06
  in the reference.
- **LMO-Q12 (open).** An influence limited to part of the mesh (its type isn't
  `all`), shared by several meshes, or with a falloff on it. Switched off
  meanwhile.
- **LMO-Q13 (answered, LMO-02b).** Operations without a row have no order in
  the reference: the same file ran both ways. Ours is the `deformers` number,
  lowest first, for the whole mesh; the report says so.
