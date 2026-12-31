## What's new

- **Join at Center**, a new checkbox in the **Symmetry** panel, off to start with.
  Points you drag stop at the mirror, and pairs that meet there become one point when
  you let go. Works with Move, Rotate, Scale, Transform and Element Move.

## Build log

- Join at Center (JC-01..31, issue #2583, branch symmetry-join-at-center). An
  Operandi design, not Modo parity. `transforms/join_at_center.rs`: `stop_at_center`
  is the last step of each preview, `join_stopped_pairs` runs when the drag is kept.
  Joined data follows Vertex Merge (`vertex_commands.rs` `join_pairs`).
- Ours: two rows pushed flat against the plane don't join at all (JC-29); after a
  joining drag the next plain drag starts fresh (JC-29b); after a stop the handle goes
  back to the selection (JC-28).
- Tests: `tests/join_at_center.rs`; `option_popovers_tests.rs`
  `join_at_center_needs_an_axis`. Not hand-checked.
- Not built: Extrude, Edge Extend, Edge Slide, Vertex Slide and Bend. They say so.
