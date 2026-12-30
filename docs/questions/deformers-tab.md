# Deformers tab: open questions

The rules are DEFORMERS.md (DFT-01..29) and SPLINE-BEZIER.md (SPB-01..21).

- **DFT-Q1 Bezier and Curve Constraint.** Being measured, so there are no
  buttons yet; the older steps that follow a drawn curve are in the Mesh Ops list.
- **DFT-Q7 The rest of Spline (SPB-20, SPB-21).** A node turned or scaled, Use
  Twist, Use Scale, Slide, Mirror, Curve Axis, Align To Spline and Use Mesh As
  Setup aren't measured yet and are left out. A turned node does nothing for now.
- **DFT-Q8 A bent setup curve moved out of its own plane (SPB-18).** The
  reference rolls the mesh 4 to 14 degrees further past the bend. No rule is
  known; ours goes without.
- **DFT-Q2 Wrap: three cages without a known rule (DFT-29).** A point in a dent
  of the cage, an open cage, and a cage with a polygon facing the other way.
  Ours: such a point stays, and such a cage gets a message and bends nothing.
- **DFT-Q6 Wrap's cage as wireframe (DFT-15).** The reference changes the cage's
  drawing to wireframe. We have no such setting per item: ours draws like any
  mesh that isn't active, which is wireframe in a new view.
- **DFT-Q3 Lag and Slack.** We have no such steps, and what they do is not
  measured.
- **DFT-Q4 Folders, containers and the two lists.** Normalizing and Deform
  Folders, Weight and Morph Containers, New Deform Item and Add Falloff
  Deformer have no counterpart in a Mesh Stack yet.
- **DFT-Q5** Two meshes selected and a weight map only one of them has: ours
  names the map on both, and the one without it says so on its row and doesn't
  move.
