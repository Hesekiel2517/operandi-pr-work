# Boolean: overlapping pieces and Union All

Rules: booleans/BOOLEAN-TYPES.md (BTY-xx, 2026-12-28).

- **BTY-Q01 (open).** What do Union and Add give when the driver meets two
  pieces of the target that overlap each other? Until it's measured they
  refuse such a target and point to Union All (`slicing/boolean.rs`
  `check_targets`, 2026-12-29).
- **BTY-Q02 (open).** Union All with UVs and with Subdivision polygons. The
  polygons keep their own UVs, cut walls get none from a rim, and the kinds
  follow the other operations: plain polygons from the command, joined ones
  from the Mesh Stack step (2026-12-29).
- **BTY-Q03 (open).** Union All in the Mesh Stack on an empty mesh with a
  driver. The step passes the empty mesh on, as the other operations do
  (`meshops/mesh_stack_items.rs` `gather`, 2026-12-29).
