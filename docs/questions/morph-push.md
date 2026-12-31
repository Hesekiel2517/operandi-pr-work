# Morph Push and the morph cage: open questions

The rules are MORPH-PUSH.md (MCG-01..13). Morph Push is built; left out:

- **MCG-Q1 Angle Correction** (MCG-03): an edge that more than two polygons
  share isn't measured. Ours counts each two neighbors in polygon order.
- **MCG-Q2 The morph cage** (MCG-06..11) is measured and comes next.
- **MCG-Q3 An absolute morph map.** Only a relative one was measured. Ours
  pushes the same way: the point's move is its stored place minus the base's.
- **MCG-Q4 Selected edges.** Points and polygons were measured; ours takes the
  edges' points.
