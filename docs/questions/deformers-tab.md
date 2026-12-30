# Deformers tab: open questions

The rules are DEFORMERS.md (DFT-01..25).

- **DFT-Q1 Spline, Bezier and Curve Constraint.** The reference makes an
  effector with node items (DFT-12, DFT-13, DFT-19). Ours follow a curve drawn
  in a mesh. Until it is decided how the buttons should work they are left out;
  the steps are in the Mesh Ops list.
- **DFT-Q2 Wrap (DFT-15, DFT-20..25).** How a wrapped point follows is
  measured for a cube as the cage only. Slanted, dented or open cages, turned
  items and four-sided faces that aren't flat are still open, so there is no
  button.
- **DFT-Q3 Lag and Slack.** We have no such steps, and what they do is not
  measured.
- **DFT-Q4 Folders, containers and the two lists.** Normalizing and Deform
  Folders, Weight and Morph Containers, New Deform Item and Add Falloff
  Deformer have no counterpart in a Mesh Stack yet.
- **DFT-Q5** Two meshes selected and a weight map only one of them has: ours
  names the map on both, and the one without it says so on its row and doesn't
  move.
