## What's new

- **Edge Bevel**: where three or more bevelled edges meet, an edge you didn't
  select that only splits a flat side no longer changes the shape of the
  corner.
- **Edge Bevel** and **Edge Chamfer** keep weight maps on the new points where
  three or more edges meet. Most of a corner's points lost their weights
  before. The polygons beside an unselected edge at such a corner keep all
  their UVs.

## Build log

- Split sides at a corner (EBK-15, branch bevel-corner-split-face, on top of
  smooth-bevel-corners). `edges/edge_bevel_junctions.rs`
  `Strips::unsplit_corner`: Round, Default and Patch, three or more strips,
  one unselected edge on a flat surface. Two strips keep EB-CB-02. Still open:
  two or more such edges on one side, and bent sides (EBK-Q04). The point is
  a `Def::OffSplit`, seen from both polygons on the split edge (Edge Chamfer's
  `flat_mitre` had lost one side's UV). `point_value` reads point maps through
  rows and corner patches. Tests:
  `edge_bevel_smooth_corner`, and with the private specs
  `edge_bevel_corner_measured`. Not hand-checked in the app.
