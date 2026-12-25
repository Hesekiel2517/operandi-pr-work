## What's new

- **Join** and **Join Averaged** (edges) take any number of edges, not just two.
  They pair them by the order you selected them, from the last one back.

## Build log

- keKit port gap 20, rule KC-05 as remeasured 2026-12-25 (branch
  edge-join-by-order). `join` and `join_groups` in `edges/edge_commands.rs`. Two
  separate edges now pair their ends by the smaller sum of squared distances
  (was plain distances).
- Closed rings are still refused, and so are more than two edges per side with
  Symmetry on: docs/questions/edge-join.md.
- The guide said Join collapses each edge to a point, which it never did; fixed.
- Tests: `join_pairs_edges_by_selection_order`, `join_refuses_a_closed_ring`.
  Not hand-checked.
