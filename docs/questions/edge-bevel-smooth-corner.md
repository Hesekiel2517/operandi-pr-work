# Edge Bevel: smooth corners

- **EBK-Q01 (answered 2026-12-29, EBK-15).** One unselected edge that splits
  a flat side at a corner of three or more rounded Edge Bevel strips: the
  corner is the plain one and that edge ends at its corner point. Built for
  Default and Patch (`Strips::unsplit_corner`); the maintainer agreed that
  points on the rim move. Where only two strips meet, the point stays on the
  edge (EB-CB-02).
- **EBK-Q04 (open).** The same corner where two or more unselected edges
  split the same side, or where the surface bends at the unselected edge.
  Not measured; each point still slides the Inset along its own edge.
- **EBK-Q02 (open).** Corners where some strips bend out and others in. The
  rule is measured (EBK-14, EBK-17), but Default fills that corner with its
  own even grid on purpose. Left as it was in every style.
- **EBK-Q03 (open).** Four strips in Edge Bevel's Default style also use the
  even grid, so only Edge Chamfer and the Patch style got the smooth surface
  there. Default keeps the grid until the maintainer wants it changed.
