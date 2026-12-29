## What's new

- **Edge Bevel** no longer folds over itself where an edge you didn't select
  runs into a corner of a sunk or raised outline at a shallow angle. The
  corner is rounded as if that edge weren't there.
- **Edge Bevel**: where three or more bevelled edges meet at an outer corner,
  an edge you didn't select that only splits a flat side no longer changes the
  shape of the corner.
- **Edge Bevel** and **Edge Chamfer** keep weight maps on the new points where
  three or more edges meet. Most of a corner's points lost their weights
  before. The polygons beside an unselected edge at such a corner keep all
  their UVs.

## Build log

- Split sides at a corner (EBK-15, EBF-01..03, branch bevel-corner-split-face,
  on top of smooth-bevel-corners). `edges/edge_bevel_junctions.rs`
  `Strips::unsplit_corner`: one unselected edge on a flat surface, where all
  strips bend outward (measured) or where the point slid along the edge would
  fold a strip (a deliberate difference, EBK-Q05). `sweep_coves` is split into
  `cove_ends` and `open_corner`, and draws its round across both polygons.
  The point is a `Def::OffSplit`, seen from both (Edge Chamfer's `flat_mitre`
  had lost one side's UV). `point_value` reads point maps through rows and
  corner patches. Still open: two or more such edges on one side, and bent
  sides (EBK-Q04). Tests: `edge_bevel_smooth_corner`, and with the private
  specs `edge_bevel_corner_measured`. Not hand-checked in the app.
