# `meshblend/`: MeshBlend live booleans (core)

MeshBlend makes live booleans of ordinary mesh items, read as smooth
surfaces, with blended strips along the seams. A MeshBlend item is a mesh
item whose Mesh Stack starts with the MeshBlend op.

## Start here

`mod.rs` names the four rules the design follows (PLAN.md rules 1-4):

1. `recipe.rs`: everything a MeshBlend item is made from, saved as the
   op's values.
2. `evaluate.rs`: a plain function, recipe and source meshes in, mesh and
   "where each polygon came from" out.
3. `commands.rs`: every edit of a recipe is one undoable command.
4. `op.rs`: the Mesh Stack op that reads the sources and runs the
   evaluator.

Then: `strips.rs` (the strip builder on the sharp boolean result),
`tidy.rs` (tidying faces a strip cuts), `check.rs` (the topology gate and
repeatability fingerprint).

`corpus/` holds small original test scenes (one per acceptance case), a
tiny software renderer for comparison pictures, and the smooth-source
setups.

## Testing

`tests/meshblend.rs`, `meshblend_corpus.rs`, `meshblend_strips.rs`.

## Gotchas

- Results must be repeatable: the same recipe and sources give the same
  mesh (the fingerprint in `check.rs`).
- The boolean itself goes through Manifold (see
  [`slicing/`](../slicing/README.md)).
