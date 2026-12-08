# `materialx/`: MaterialX graphs (core)

Operandi's own MaterialX reader and writer (no MaterialX C++ library),
with the node definitions it needs bundled. MaterialX is the saved master
copy of a material: the shader tree has a MaterialX form, and graphs the
tree can't show as layers are kept whole.

The owner file is `../materialx.rs` (module list and top-level entry
points). The bundled `.mtlx` library files are in
`crates/operandi-core/materialx/` (Apache-2.0).

## Start here

- `doc.rs`, `write.rs`: a MaterialX document as plain data, and back to
  text.
- `import.rs`, `export.rs`: `.mtlx` import (surface shader → OpenPBR
  inputs) and export (a Material Group → `open_pbr_surface`).
- `tree.rs`, `tree_library.rs`, `tree_standard.rs`: the shader tree's
  MaterialX form, its `operandi_*` node definitions, and the same as
  standard MaterialX.
- `graph.rs`, `saved.rs`: graphs kept whole, and what a scene file saves.
- `cycles.rs`: MaterialX graphs translated to Cycles nodes.
- `view.rs`: a graph as boxes and links for the Node View panel.
- `colour.rs`, `stdlib.rs`, `library_probe.rs`: colour spaces, the
  bundled library, an opt-in probe.

## Testing

Unit tests in this folder: `tests.rs` (MX-T1..T4 and the round trip),
`cycles_tests.rs`, `tree_tests.rs`, `tree_library_tests.rs` (checks the
library against the tree's own sums with a small evaluator),
`tree_standard_tests.rs`. Run `cargo test --locked --workspace -- materialx::`.

## Gotchas

- Every colour becomes linear Rec.709, Operandi's working space.
- Changing a tree node's maths means changing `tree_library.rs` too; its
  tests compare the two.

## See also

[MATERIALX_GRAPHS.md](../../../../docs/MATERIALX_GRAPHS.md).
