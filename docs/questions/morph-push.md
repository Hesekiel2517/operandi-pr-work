# Morph Push and the morph cage: open questions

The rules are MORPH-PUSH.md (MCG-01..18). Morph Push and the morph cage are built; left out:

- **MCG-Q1 Angle Correction** (MCG-03): an edge that more than two polygons
  share isn't measured. Ours counts each two neighbors in polygon order.
- **MCG-Q2 The morph cage on a mesh with deformers.** MCG-11 says it draws with
  Enable Deformers on or off, but not whether the solid mesh and the lines
  follow the deformers. Until that is measured, a mesh something else shapes
  (deformers, a Mesh Stack) draws as in Default.
- **MCG-Q3 An absolute morph map.** Only a relative one was measured. Ours
  pushes the same way: the point's move is its stored place minus the base's.
- **MCG-Q4 Selected edges.** Points and polygons were measured; ours takes the
  edges' points.
