# Morph Push and the morph cage: open questions

The rules are MORPH-PUSH.md (MCG-01..06). Morph Push is built; left out:

- **MCG-Q1 Angle Correction** (MCG-03): the factor at an uneven corner isn't
  measured, so its row is greyed out and `morph.push` has no argument for it.
- **MCG-Q2 The morph cage** (MCG-06): how each drawing looks isn't measured.
  Nothing of it is built.
- **MCG-Q3 An absolute morph map.** Only a relative one was measured. Ours
  pushes the same way: the point's move is its stored place minus the base's.
- **MCG-Q4 Selected edges.** Points and polygons were measured; ours takes the
  edges' points.
