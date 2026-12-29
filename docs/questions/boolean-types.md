# Boolean: overlapping pieces and Union All

Rules: booleans/BOOLEAN-TYPES.md (BTY-xx, 2026-12-28).

- **BTY-Q01 (open for the maintainer).** What should Union and Add give when
  the driver meets two pieces of the target that overlap each other? The
  reference leaves the overlap in or makes holes (OPEN-3), so for now they
  refuse such a target and point to Union All (`slicing/boolean.rs`
  `check_targets`, 2026-12-29).
- **BTY-Q02 (open for the maintainer).** Union All with UVs, weights, colors
  and morphs. The polygons keep their own values and new corners get those of
  their place, as with the other operations (`slicing/boolean.rs`,
  2026-12-29). The reference empties them (OPEN-2), which looks like a fault.
- **BTY-Q03 (open).** Union All in the Mesh Stack on an empty mesh with a
  driver. The step passes the empty mesh on, as the other operations do
  (`meshops/mesh_stack_items.rs` `gather`, 2026-12-29).
