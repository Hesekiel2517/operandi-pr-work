## What's new

- **Boolean** cuts many shapes it used to refuse: sides that touch or almost
  touch, long rows of cuts snapped to the grid, many small cuts close
  together, mirrored items, and twisted hair-thin strips left by a bevel.
- When a polygon can't be cut, the message can now show you which one.
- **Boolean** is faster on heavy meshes.

## Build log

- Needless refusals (BOOL-11, branch boolean-hard-cases). None of the cases
  gave a wrong result before; they were refused.
  - A mesh touching itself is no longer "passes through itself":
    `slicing/boolean_contact.rs` looks at how often the surface winds round
    places next to the contact.
  - The two engines were said to differ over flaps with nothing inside:
    `drop_flat_shells`, and `engines_agree` compares where the volume is.
  - Manifold 4.0.0 (was 3.5.5, which changed a sound mesh while loading it).
  - boolmesh joins points in exactly one place: `boolmesh_solid` nudges the
    second one. Two polygons splitting along one line: `halve_edge`.
  - Polygons the triangulator refuses: the engine's own, then `twisted_quad`.
  - A rebuild that doesn't close is tried without slivers, then with each
    part's points apart.
  - Mirrored items in the direct command: `Gathered::facing_out`,
    `append_item`.
- Measured, one cloud machine with 4 cores, Subtract, before and after:
  100k polygons minus a box 2.3 s, 1.8 s; minus an equal ball 4.2 s, 2.5 s;
  1M minus an equal ball 70 s, 35 s. The engines now run side by side.
- Tests: `boolean_hard_cases.rs`. Also run by hand: 24 rows of 200 cuts and
  2,900 pairs in three operations; one pair (two balls turned by a hair)
  is still refused, none is wrong.
- `cutters_a_tool_draws_in_the_drivers_group_cut_while_dragging`
  (`kit_event_tools.rs`) keeps the way to a live Boolean from a kit's tool.
